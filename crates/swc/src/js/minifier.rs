use std::{
    collections::BTreeMap,
    hash::{Hash, Hasher},
    mem::discriminant,
};

use swc_next_allocator::Allocator;
#[cfg(feature = "bridge")]
use swc_next_bridge::bridge;
#[cfg(all(feature = "bridge", not(target_family = "wasm")))]
use swc_next_bridge::napi;
use swc_next_ecma_ast::{DUMMY_SP, Diagnostic, Severity, SourceType};
use swc_next_ecma_codegen::{Comments, Options as GeneratorOptions, SourceMap, generate};
use swc_next_ecma_minifier::{
    CompressOptions, DefineValue, MangleOptions, Minifier, MinifierOptions, PropertyMangleOptions,
};
use swc_next_ecma_parser::{CommentMode, NoTokenParserConfig, Options as ParserOptions, Parser};
use swc_next_ecma_semantic::{SyntaxChecks, check_syntax};

use super::{CommentsOption, JsMinifyApiOptions, JsOutput};

use crate::BoolOr;

#[cfg(feature = "bridge")]
pub mod bridge;

/// ECMAScript edition for syntax introduced by compression.
#[cfg_attr(
    feature = "bridge",
    bridge(string_enum = "lowercase", js_name = "MinifyTarget")
)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum JsMinifyTarget {
    Es5,
    Es2015,
    Es2016,
    Es2017,
    Es2018,
    Es2019,
    Es2020,
    Es2021,
    Es2022,
    Es2023,
    Es2024,
    Es2025,
    Es2026,
    EsNext,
}

impl JsMinifyTarget {
    fn edition(self) -> u16 {
        match self {
            Self::Es5 => 5,
            Self::Es2015 => 2015,
            Self::Es2016 => 2016,
            Self::Es2017 => 2017,
            Self::Es2018 => 2018,
            Self::Es2019 => 2019,
            Self::Es2020 => 2020,
            Self::Es2021 => 2021,
            Self::Es2022 => 2022,
            Self::Es2023 => 2023,
            Self::Es2024 => 2024,
            Self::Es2025 => 2025,
            Self::Es2026 => 2026,
            Self::EsNext => u16::MAX,
        }
    }
}

/// JavaScript minification options.
#[cfg_attr(feature = "bridge", bridge(object, js_name = "MinifierConfig"))]
#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(default, rename_all = "camelCase", deny_unknown_fields)
)]
#[derive(Clone, Debug, Default, Eq, Hash, PartialEq)]
pub struct JsMinifierConfig {
    /// Newest syntax compression can introduce.
    ///
    /// @default "es2019"
    pub target: Option<JsMinifyTarget>,
    /// `false` disables compression. `true` uses default options.
    ///
    /// @default true
    #[cfg_attr(feature = "bridge", bridge(ts_type = "boolean | CompressConfig"))]
    pub compress: Option<BoolOr<JsCompressConfig>>,
    /// `false` disables mangling. `true` uses default options.
    ///
    /// @default true
    #[cfg_attr(feature = "bridge", bridge(ts_type = "boolean | MangleConfig"))]
    pub mangle: Option<BoolOr<JsMangleConfig>>,
}

impl From<JsMinifierConfig> for MinifierOptions {
    fn from(options: JsMinifierConfig) -> Self {
        let defaults = Self::default();
        let mut compress = match options.compress {
            None => defaults.compress,
            Some(BoolOr::Bool(false)) => None,
            Some(BoolOr::Bool(true)) => Some(CompressOptions::default()),
            Some(BoolOr::Options(options)) => Some(options.into()),
        };
        if let (Some(compress), Some(target)) = (&mut compress, options.target) {
            compress.target = target.edition();
        }
        Self {
            compress,
            mangle: match options.mangle {
                None => defaults.mangle,
                Some(BoolOr::Bool(false)) => None,
                Some(BoolOr::Bool(true)) => Some(MangleOptions::default()),
                Some(BoolOr::Options(options)) => Some(options.into()),
            },
        }
    }
}

/// Constant value for `JsCompressConfig::defines`, written in JSON as `null`,
/// a boolean, a number, or a string.
#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(untagged))]
#[derive(Clone, Debug)]
pub enum JsDefineValue {
    Null,
    Boolean(bool),
    Number(f64),
    String(String),
}

impl PartialEq for JsDefineValue {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Null, Self::Null) => true,
            (Self::Boolean(a), Self::Boolean(b)) => a == b,
            (Self::Number(a), Self::Number(b)) => {
                a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
            }
            (Self::String(a), Self::String(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for JsDefineValue {}

impl Hash for JsDefineValue {
    fn hash<H: Hasher>(&self, state: &mut H) {
        discriminant(self).hash(state);
        match self {
            Self::Null => {}
            Self::Boolean(value) => value.hash(state),
            Self::Number(value) => {
                let bits = if value.is_nan() {
                    f64::NAN.to_bits()
                } else {
                    value.to_bits()
                };
                bits.hash(state);
            }
            Self::String(value) => value.hash(state),
        }
    }
}

impl From<JsDefineValue> for DefineValue {
    fn from(value: JsDefineValue) -> Self {
        match value {
            JsDefineValue::Null => Self::Null,
            JsDefineValue::Boolean(value) => Self::Boolean(value),
            JsDefineValue::Number(value) => Self::Number(value),
            JsDefineValue::String(value) => Self::String(value),
        }
    }
}

/// Compression options. All default to true unless noted.
#[cfg_attr(feature = "bridge", bridge(object, js_name = "CompressConfig"))]
#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(default, rename_all = "camelCase", deny_unknown_fields)
)]
#[derive(Clone, Debug, Default, Eq, Hash, PartialEq)]
pub struct JsCompressConfig {
    /// Shorten arrow functions and object methods that only return a value.
    pub arrows: Option<bool>,
    /// Remove empty statements and unnecessary blocks.
    pub blocks: Option<bool>,
    /// Shorten boolean literals, truthiness contexts, negations, and boolean
    /// conditionals.
    pub booleans: Option<bool>,
    /// Move single-use local values and assignments into their next read.
    /// Assumes that reads of global variables have no side effects.
    pub collapse_vars: Option<bool>,
    /// Shorten comparisons whose operand types permit it. Assumes that no
    /// value is `document.all`.
    pub comparisons: Option<bool>,
    /// Shorten conditional statements and expressions, including `?.`/`??`
    /// (ES2020) and logical assignments (ES2021).
    pub conditionals: Option<bool>,
    /// Change never-reassigned `const` declarations to `let` at ES2015+.
    pub const_to_let: Option<bool>,
    /// Remove code that never runs: branches whose condition is known to be
    /// truthy or falsy, loops whose condition is a falsy constant, and
    /// statements after jumps. The side effects of a removed condition and
    /// hoisted `var` names stay.
    pub dead_code: Option<bool>,
    /// Constants that replace reads of global names and property chains,
    /// such as `{ "process.env.NODE_ENV": "production" }`. Values are `null`,
    /// booleans, numbers, or strings. Defaults to none.
    #[cfg_attr(
        feature = "bridge",
        bridge(ts_type = "Record<string, null | boolean | number | string>")
    )]
    pub defines: Option<BTreeMap<String, JsDefineValue>>,
    /// Remove `"use strict"` directives that have no effect.
    pub directives: Option<bool>,
    /// Replace calls of global `console` methods with `undefined`, without
    /// evaluating their arguments. Defaults to false.
    pub drop_console: Option<bool>,
    /// Remove `debugger` statements.
    pub drop_debugger: Option<bool>,
    /// Fold constant expressions when the result is shorter.
    pub evaluate: Option<bool>,
    /// Shorten the unshadowed global constants `undefined`, `Infinity`, and
    /// `NaN`.
    pub global_defs: Option<bool>,
    /// Move function declarations before the statements they separate.
    pub hoist_funs: Option<bool>,
    /// Replace `var` declarations in functions with assignments when that
    /// is shorter. Defaults to false.
    pub hoist_vars: Option<bool>,
    /// Shorten conditional returns, tail jumps (`return void 0`, trailing
    /// `return;`/`continue;`/`break;`), and adjacent identical `switch` cases.
    pub if_return: Option<bool>,
    /// Drop unused or unpassed IIFE parameters (including unused middle
    /// parameters) and unused pure call arguments.
    pub iife_params: Option<bool>,
    /// Inline calls to single-return functions, void-body IIFEs, and trivial
    /// wrapper functions.
    pub inline: Option<bool>,
    /// Join adjacent declarations of the same kind, move `var` into a
    /// following `for` init, hoist uninitialized `var` names to the first
    /// `var` in a function, and, with `sequences` and `pristineGlobals`,
    /// move following property assignments into an object literal
    /// initializer.
    pub join_vars: Option<bool>,
    /// Keep the unused names of class expressions, and keep anonymous classes
    /// in the bindings that name them. Mangling still shortens these names
    /// unless `mangle.keepClassNames` is set too. Defaults to false.
    pub keep_class_names: Option<bool>,
    /// Keep unused trailing parameters of functions that are not called
    /// immediately.
    pub keep_fargs: Option<bool>,
    /// Keep the unused names of function expressions and the names of
    /// functions that move to their use, and keep anonymous functions in the
    /// bindings that name them. Mangling still shortens these names unless
    /// `mangle.keepFnNames` is set too. Defaults to false.
    pub keep_fn_names: Option<bool>,
    /// Shorten loops, such as `while (true)` to `for (;;)`, and move a
    /// leading `if (a) break;` into the loop test.
    pub loops: Option<bool>,
    /// Negate immediately invoked function expressions in statement position.
    pub negate_iife: Option<bool>,
    /// Assume standard global constructors, built-in namespaces including
    /// `console`, and built-in prototypes are unmodified to simplify builtin
    /// calls, remove unused `new Map()`, `new Set()`, `new WeakMap()`, and
    /// `new WeakSet()` without arguments (with a `target` of ES2015 or later)
    /// and unused `Object.keys` calls on object and array literals, and move
    /// values past reads of static properties of built-in namespaces, such as
    /// `Math.max`, and of `console` methods, such as `console.log`.
    pub pristine_globals: Option<bool>,
    /// Shorten property names, such as `a["b"]` to `a.b`.
    pub properties: Option<bool>,
    /// Names of functions, such as `Math.floor`, whose calls have no side
    /// effects when their values are unused. Defaults to none.
    pub pure_funcs: Option<Vec<String>>,
    /// Move single-use local functions to their only reference.
    pub reduce_funcs: Option<bool>,
    /// Inline safe local constants and `this` aliases (`var self = this`)
    /// when the replacement is shorter. Reads of top-level and exported
    /// `const` bindings also take their values, and those declarations stay.
    pub reduce_vars: Option<bool>,
    /// Join expression statements with comma operators.
    pub sequences: Option<bool>,
    /// Remove unused computations that have no side effects.
    pub side_effects: Option<bool>,
    /// Shorten `typeof` comparisons with `"undefined"`.
    pub typeofs: Option<bool>,
    /// Remove unused top-level declarations and inline top-level constants.
    /// Exported bindings are kept. Always on for a module, which is how the
    /// source is parsed. Defaults to false.
    pub top_level: Option<bool>,
    /// Remove unused local declarations, unused function/class expression
    /// names, unused `catch` bindings (ES2019), and write-only `var` and
    /// `let` bindings, preserving initializer side effects.
    pub unused: Option<bool>,
}

impl From<JsCompressConfig> for CompressOptions {
    fn from(options: JsCompressConfig) -> Self {
        let defaults = Self::default();
        Self {
            target: defaults.target,
            arrows: options.arrows.unwrap_or(defaults.arrows),
            blocks: options.blocks.unwrap_or(defaults.blocks),
            booleans: options.booleans.unwrap_or(defaults.booleans),
            collapse_vars: options.collapse_vars.unwrap_or(defaults.collapse_vars),
            comparisons: options.comparisons.unwrap_or(defaults.comparisons),
            conditionals: options.conditionals.unwrap_or(defaults.conditionals),
            const_to_let: options.const_to_let.unwrap_or(defaults.const_to_let),
            dead_code: options.dead_code.unwrap_or(defaults.dead_code),
            defines: options
                .defines
                .map(|defines| {
                    defines
                        .into_iter()
                        .map(|(key, value)| (key, value.into()))
                        .collect()
                })
                .unwrap_or(defaults.defines),
            directives: options.directives.unwrap_or(defaults.directives),
            drop_console: options.drop_console.unwrap_or(defaults.drop_console),
            drop_debugger: options.drop_debugger.unwrap_or(defaults.drop_debugger),
            evaluate: options.evaluate.unwrap_or(defaults.evaluate),
            global_defs: options.global_defs.unwrap_or(defaults.global_defs),
            hoist_funs: options.hoist_funs.unwrap_or(defaults.hoist_funs),
            hoist_vars: options.hoist_vars.unwrap_or(defaults.hoist_vars),
            if_return: options.if_return.unwrap_or(defaults.if_return),
            iife_params: options.iife_params.unwrap_or(defaults.iife_params),
            inline: options.inline.unwrap_or(defaults.inline),
            join_vars: options.join_vars.unwrap_or(defaults.join_vars),
            keep_class_names: options
                .keep_class_names
                .unwrap_or(defaults.keep_class_names),
            keep_fargs: options.keep_fargs.unwrap_or(defaults.keep_fargs),
            keep_fn_names: options.keep_fn_names.unwrap_or(defaults.keep_fn_names),
            loops: options.loops.unwrap_or(defaults.loops),
            negate_iife: options.negate_iife.unwrap_or(defaults.negate_iife),
            pristine_globals: options
                .pristine_globals
                .unwrap_or(defaults.pristine_globals),
            properties: options.properties.unwrap_or(defaults.properties),
            pure_funcs: options.pure_funcs.unwrap_or(defaults.pure_funcs),
            reduce_funcs: options.reduce_funcs.unwrap_or(defaults.reduce_funcs),
            reduce_vars: options.reduce_vars.unwrap_or(defaults.reduce_vars),
            sequences: options.sequences.unwrap_or(defaults.sequences),
            side_effects: options.side_effects.unwrap_or(defaults.side_effects),
            typeofs: options.typeofs.unwrap_or(defaults.typeofs),
            top_level: options.top_level.unwrap_or(defaults.top_level),
            unused: options.unused.unwrap_or(defaults.unused),
        }
    }
}

/// Mangling options.
#[cfg_attr(feature = "bridge", bridge(object, js_name = "MangleConfig"))]
#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(default, rename_all = "camelCase", deny_unknown_fields)
)]
#[derive(Clone, Debug, Default, Eq, Hash, PartialEq)]
pub struct JsMangleConfig {
    /// Keep class names, also the property keys that `props` would rename and
    /// that name anonymous classes. Compression still removes the unused
    /// names of class expressions, and moves anonymous classes out of the
    /// bindings that name them, unless `compress.keepClassNames` is set too.
    /// Defaults to false.
    pub keep_class_names: Option<bool>,
    /// Keep function names, also the property keys that `props` would rename
    /// and that name anonymous functions and methods. Compression still
    /// removes the unused names of function expressions and the names of
    /// functions that move to their use, and moves anonymous functions out of
    /// the bindings that name them, unless `compress.keepFnNames` is set too.
    /// Defaults to false.
    pub keep_fn_names: Option<bool>,
    /// Property name mangling. Defaults to disabled.
    #[cfg_attr(feature = "bridge", bridge(ts_type = "ManglePropsConfig"))]
    pub props: Option<JsManglePropsConfig>,
    /// Names that are never mangled and that mangled names never take.
    pub reserved: Option<Vec<String>>,
    /// Mangle top-level names too. Exported names are kept. Always on for a
    /// module, which is how the source is parsed. Defaults to false.
    pub top_level: Option<bool>,
}

impl From<JsMangleConfig> for MangleOptions {
    fn from(options: JsMangleConfig) -> Self {
        let defaults = Self::default();
        Self {
            char_freq: defaults.char_freq,
            keep_class_names: options
                .keep_class_names
                .unwrap_or(defaults.keep_class_names),
            keep_fn_names: options.keep_fn_names.unwrap_or(defaults.keep_fn_names),
            props: options.props.map(Into::into),
            reserved: options.reserved.unwrap_or(defaults.reserved),
            top_level: options.top_level.unwrap_or(defaults.top_level),
        }
    }
}

/// Property mangling options.
#[cfg_attr(feature = "bridge", bridge(object, js_name = "ManglePropsConfig"))]
#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(rename_all = "camelCase", deny_unknown_fields)
)]
#[derive(Clone, Debug, Default, Eq, Hash, PartialEq)]
pub struct JsManglePropsConfig {
    /// Mangle only the names that this regular expression matches. The
    /// pattern uses the syntax of the Rust `regex` crate and has no slashes
    /// or flags: write `^_`, not `/^_/`. An empty pattern mangles nothing; a
    /// pattern that does not compile, such as one with a lookaround, is
    /// reported as an error.
    pub regex: String,
    /// Exclude property names matching this regular expression (Rust `regex`
    /// syntax, such as `^__`), even when they also match `regex`.
    #[cfg_attr(feature = "serde", serde(default))]
    pub exclude_regex: Option<String>,
    /// Property names that are never mangled and never generated.
    #[cfg_attr(feature = "serde", serde(default))]
    pub reserved: Option<Vec<String>>,
    /// Also mangle quoted property keys and string keys (e.g. `a["b"]`,
    /// `{ "b": 1 }`, `"b" in a`). Defaults to false.
    #[cfg_attr(feature = "serde", serde(default))]
    pub mangle_quoted: Option<bool>,
}

impl From<JsManglePropsConfig> for PropertyMangleOptions {
    fn from(options: JsManglePropsConfig) -> Self {
        let defaults = Self::default();
        Self {
            regex: options.regex,
            exclude_regex: options.exclude_regex,
            reserved: options.reserved.unwrap_or(defaults.reserved),
            mangle_quoted: options.mangle_quoted.unwrap_or(defaults.mangle_quoted),
        }
    }
}

/// Minify JavaScript source without lowering TypeScript or JSX syntax.
///
/// Compression and mangling use the minifier configuration. Compact printing
/// defaults to true and can be disabled with `generator.minify = false`.
pub fn minify_js(source: &str, options: JsMinifyApiOptions) -> JsOutput {
    let mut output = JsOutput::default();
    fn has_errors(diagnostics: &[Diagnostic]) -> bool {
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error)
    }

    let parser_options = options.parser.unwrap_or_default();
    let output_comments = options.comments.unwrap_or(CommentsOption::None);

    // ======================= Parse =======================
    let allocator = Allocator::default();
    let mut ast = {
        let comments = match parser_options.comments {
            Some(comments) => comments.into(),
            None if output_comments == CommentsOption::All => CommentMode::Flat,
            None => CommentMode::Annotations,
        };
        let source_type = {
            let inferred = options.filename.as_deref().map(SourceType::from_path);
            let explicit = parser_options.source_type.map(Into::into);
            explicit.or(inferred).unwrap_or(SourceType::Unambiguous)
        };
        let lang = parser_options.lang.map(Into::into).unwrap_or_default();
        let preserve_parens = parser_options.preserve_parens.unwrap_or(false);
        let parser = ParserOptions {
            source_type,
            lang,
            comments,
            preserve_parens,
            ..ParserOptions::default()
        };
        let parsed = Parser::init(&allocator, source, parser, NoTokenParserConfig).parse();
        output.diagnostics.extend(parsed.diagnostics);
        if has_errors(&output.diagnostics) {
            return output;
        }
        parsed.ast
    };

    // ======================= Analyze =======================
    if parser_options.semantic_errors.unwrap_or(false) {
        let diagnostics = check_syntax(&ast, SyntaxChecks::all());
        output.diagnostics.extend(diagnostics);
        if has_errors(&output.diagnostics) {
            return output;
        }
    }

    // ======================= Minify =======================
    {
        let config = options.minifier.unwrap_or_default();
        let minifier: MinifierOptions = config.into();
        let regex_error = minifier
            .mangle
            .as_ref()
            .and_then(|mangle| mangle.props.as_ref())
            .and_then(PropertyMangleOptions::regex_error);
        if let Some(error) = regex_error {
            let mut diagnostic = Diagnostic::error("Invalid property mangling regex", DUMMY_SP);
            diagnostic.help = Some(error.into());
            output.diagnostics.push(diagnostic);
            return output;
        }
        Minifier::minify(&mut ast, minifier);
    }

    // ======================= Generate =======================
    {
        let generator_options = options.generator.unwrap_or_default();
        let mut generator = GeneratorOptions::from(generator_options);
        generator.minify = generator_options.minify.unwrap_or(true);
        let source_map = options.source_map.unwrap_or(false);
        let filename = options.filename.as_deref().unwrap_or("input.js");
        generator.source_map_path = source_map.then(|| filename.into());
        generator.comments =
            if options.comments.unwrap_or(CommentsOption::None) == CommentsOption::All {
                Comments::all()
            } else {
                Comments::none()
            };
        let generated = generate(&ast, generator);
        output.code = generated.code;
        output.map = generated.map.map(SourceMap::into_owned);
    }

    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn property_regex(regex: &str) -> JsMinifyApiOptions {
        let props = JsManglePropsConfig {
            regex: regex.into(),
            ..JsManglePropsConfig::default()
        };
        let mangle = JsMangleConfig {
            props: Some(props),
            ..JsMangleConfig::default()
        };
        JsMinifyApiOptions {
            minifier: Some(JsMinifierConfig {
                mangle: Some(BoolOr::Options(mangle)),
                ..JsMinifierConfig::default()
            }),
            ..JsMinifyApiOptions::default()
        }
    }

    fn has_error(output: &JsOutput) -> bool {
        output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error)
    }

    fn minify_compact(source: &str, compress: Option<JsCompressConfig>) -> String {
        let options = JsMinifyApiOptions {
            minifier: Some(JsMinifierConfig {
                compress: compress.map(BoolOr::Options),
                mangle: Some(BoolOr::Bool(false)),
                ..JsMinifierConfig::default()
            }),
            generator: Some(crate::js::generator::JsGeneratorConfig {
                minify: Some(true),
                ..Default::default()
            }),
            ..JsMinifyApiOptions::default()
        };
        let output = minify_js(source, options);
        assert!(!has_error(&output));
        output.code
    }

    fn minify_mapped(source: &str, compress: Option<JsCompressConfig>) -> Mapped {
        let options = JsMinifyApiOptions {
            source_map: Some(true),
            minifier: Some(JsMinifierConfig {
                compress: compress.map(BoolOr::Options),
                ..JsMinifierConfig::default()
            }),
            generator: Some(crate::js::generator::JsGeneratorConfig {
                minify: Some(true),
                ..Default::default()
            }),
            ..JsMinifyApiOptions::default()
        };
        let output = minify_js(source, options);
        assert!(!has_error(&output));
        let map = output.map.unwrap();
        let decoded = sourcemap::SourceMap::from_slice(map.to_json_string(None).as_bytes());
        Mapped {
            code: output.code,
            mappings: map.mappings,
            map: decoded.unwrap(),
        }
    }

    struct Mapped {
        code: String,
        mappings: String,
        map: sourcemap::SourceMap,
    }

    impl Mapped {
        /// Returns the original position and name of the only segment at the
        /// generated column of the first `needle` in the single-line output.
        #[track_caller]
        fn segment_at(&self, needle: &str) -> ((u32, u32), Option<&str>) {
            let column = self.code.find(needle).unwrap() as u32;
            let mut segments = self
                .map
                .tokens()
                .filter(|token| token.get_dst() == (0, column));
            let segment = segments.next().unwrap();
            assert!(segments.next().is_none());
            (segment.get_src(), segment.get_name())
        }
    }

    #[test]
    fn source_maps() {
        let page = "export default function Page() {\n  throw new Error('boom')\n}";
        let keep_new = JsCompressConfig {
            pristine_globals: Some(false),
            ..JsCompressConfig::default()
        };

        let output = minify_mapped(page, None);
        assert_eq!(
            output.code,
            "export default function Page(){throw Error(\"boom\")}"
        );
        assert_eq!(output.segment_at("Error"), ((1, 8), None));

        let output = minify_mapped("export const a = new Array(3)", None);
        assert_eq!(output.code, "export const a=Array(3);");
        assert_eq!(output.segment_at("Array"), ((0, 17), None));

        let output = minify_mapped(page, Some(keep_new));
        assert_eq!(
            output.code,
            "export default function Page(){throw new Error(\"boom\")}"
        );
        assert_eq!(output.segment_at("new"), ((1, 8), None));
        assert_eq!(output.segment_at("Error"), ((1, 12), None));

        let output = minify_mapped("export function f(o) { return o.run(1) }", None);
        assert_eq!(output.code, "export function f(n){return n.run(1)}");
        assert_eq!(output.segment_at("f("), ((0, 16), None));
        assert_eq!(output.segment_at("n)"), ((0, 18), Some("o")));
        assert_eq!(output.segment_at("n.run"), ((0, 30), Some("o")));
        assert_eq!(
            output.mappings,
            "AAAA,OAAO,SAAS,CAAC,CAACA,EAAG,CAAE,OAAOA,EAAE,IAAI,CAAC,CAAE"
        );

        let options = JsMinifyApiOptions {
            source_map: Some(true),
            ..property_regex("^_")
        };
        let source = "export const a = { _b: 1 }; a._b;";
        let output = minify_js(source, options);
        assert!(!has_error(&output));
        assert!(!output.code.contains("_b"));
        let map = output.map.unwrap();
        assert_eq!(map.names, ["_b"]);
        let decoded =
            sourcemap::SourceMap::from_slice(map.to_json_string(None).as_bytes()).unwrap();
        let columns: Vec<_> = decoded
            .tokens()
            .filter(|token| token.get_name() == Some("_b"))
            .map(|token| token.get_src_col() as usize)
            .collect();
        assert_eq!(
            columns,
            [source.find("_b").unwrap(), source.rfind("_b").unwrap()]
        );

        let mut quoted_options = JsMinifyApiOptions {
            source_map: Some(true),
            ..property_regex("^_")
        };
        if let Some(BoolOr::Options(mangle)) = quoted_options
            .minifier
            .as_mut()
            .and_then(|m| m.mangle.as_mut())
            && let Some(props) = mangle.props.as_mut()
        {
            props.mangle_quoted = Some(true);
        }
        let source = r#"export const a = { "_display-name": 1 }; export const { "_display-name": v } = a; a["_display-name"]; "_display-name" in a;"#;
        let output = minify_js(source, quoted_options);
        assert!(!has_error(&output));
        assert!(!output.code.contains("_display-name"));
        let map = output.map.unwrap();
        assert_eq!(map.names, ["_display-name"]);
        let decoded =
            sourcemap::SourceMap::from_slice(map.to_json_string(None).as_bytes()).unwrap();
        let columns: Vec<_> = decoded
            .tokens()
            .filter(|token| token.get_name() == Some("_display-name"))
            .map(|token| token.get_src_col() as usize)
            .collect();
        let expected: Vec<_> = source
            .match_indices(r#""_display-name""#)
            .map(|(index, _)| index)
            .collect();
        assert_eq!(columns, expected);

        let source = "function logError() {\n  const error = new Error('ssr-error-log')\n  console.error(error)\n}\n\nexport default function Page() {\n  logError()\n  return null\n}";
        // Keep the moved function body as a call, which `collapse_vars` would remove.
        let keep_call = JsCompressConfig {
            collapse_vars: Some(false),
            ..JsCompressConfig::default()
        };
        let output = minify_mapped(source, Some(keep_call));
        assert_eq!(
            output.code,
            "export default function Page(){return(()=>{let r=Error(\"ssr-error-log\");console.error(r)})(),null}"
        );
        assert_eq!(output.segment_at("(),null"), ((6, 2), None));
        assert_eq!(output.segment_at("),null"), ((6, 11), None));

        let output = minify_mapped("(function () { this.a() })()", None);
        assert_eq!(output.code, "!function(){this.a()}();");
        assert_eq!(
            output.mappings,
            "AAAA,CAAC,QAAS,EAAG,CAAE,KAAK,EAAE,CAAE,EAAG"
        );
    }

    #[test]
    fn parenthesized_expressions() {
        let keep_effects = JsCompressConfig {
            side_effects: Some(false),
            ..JsCompressConfig::default()
        };
        let no_eval = JsCompressConfig {
            evaluate: Some(false),
            ..JsCompressConfig::default()
        };

        let output = minify_compact("export function f(x){if(x&(8|16))return x&(1<<9)}", None);
        assert_eq!(output, "export function f(x){if(x&24)return x&512}");
        assert_eq!(minify_compact(&output, None), output);

        let output = minify_compact("export function f(a,b,c){return(a+b)*c}", None);
        assert_eq!(output, "export function f(a,b,c){return(a+b)*c}");

        let output = minify_compact("export function f(a){return(a?.b).c}", None);
        assert_eq!(output, "export function f(a){return(a?.b).c}");

        let output = minify_compact("({a:1});", Some(keep_effects.clone()));
        assert_eq!(output, "({a:1});");

        let output = minify_compact("(\"use strict\");", Some(keep_effects.clone()));
        assert_eq!(output, "(\"use strict\");");

        let output = minify_compact("export function f(){(\"use strict\");}", Some(keep_effects));
        assert_eq!(output, "export function f(){(\"use strict\")}");

        let output = minify_compact("export function f(a){return(-a)**2}", None);
        assert_eq!(output, "export function f(a){return(-a)**2}");

        let output = minify_compact("export function f(){return(-1)**2}", Some(no_eval));
        assert_eq!(output, "export function f(){return(-1)**2}");

        let output = minify_compact("export const f=()=>({a:1});", None);
        assert_eq!(output, "export const f=()=>({a:1});");
    }

    #[test]
    fn optimizer_annotations() {
        let source = "/* ordinary */ /* @__PURE__ */ /* wrapper */ wrap(effect());";
        for comments in [None, Some(CommentsOption::None), Some(CommentsOption::All)] {
            let options = JsMinifyApiOptions {
                comments,
                ..Default::default()
            };
            let output = minify_js(source, options);
            assert!(!has_error(&output));
            assert!(!output.code.contains("wrap("));
            assert!(output.code.contains("effect()"));
            assert_eq!(
                output.code.contains("ordinary"),
                comments == Some(CommentsOption::All)
            );
        }

        let output = minify_js("/* example: #__PURE__ */ keep();", Default::default());
        assert!(output.code.contains("keep()"));

        let output = minify_js("// #__PURE__\nwrap(effect());", Default::default());
        assert!(!has_error(&output));
        assert!(!output.code.contains("wrap("));
        assert!(output.code.contains("effect()"));

        let output = minify_js("/** @__PURE__ */ wrap(effect());", Default::default());
        assert!(!has_error(&output));
        assert!(!output.code.contains("wrap("));
        assert!(output.code.contains("effect()"));

        let output = minify_js("/* #__PURE__ note */ wrap(effect());", Default::default());
        assert!(!has_error(&output));
        assert!(!output.code.contains("wrap("));
        assert!(output.code.contains("effect()"));

        let output = minify_js("/* #__PURE__ */ (foo());", Default::default());
        assert!(!has_error(&output));
        assert!(!output.code.contains("foo"));

        let output = minify_js(
            "export function f(foo){return /* #__PURE__ */ (foo())}",
            JsMinifyApiOptions {
                comments: Some(CommentsOption::All),
                minifier: Some(JsMinifierConfig {
                    mangle: Some(BoolOr::Bool(false)),
                    ..JsMinifierConfig::default()
                }),
                generator: Some(crate::js::generator::JsGeneratorConfig {
                    minify: Some(true),
                    ..Default::default()
                }),
                ..JsMinifyApiOptions::default()
            },
        );
        assert!(!has_error(&output));
        assert_eq!(
            output.code,
            "export function f(foo){return/* #__PURE__ */foo()}"
        );

        let output = minify_js(
            "/* #__PURE__ */ (function(){effect()})();",
            Default::default(),
        );
        assert!(!has_error(&output));
        assert!(!output.code.contains("effect"));

        for comments in [None, Some(CommentsOption::All)] {
            let options = JsMinifyApiOptions {
                comments,
                minifier: Some(JsMinifierConfig {
                    mangle: Some(BoolOr::Bool(false)),
                    ..JsMinifierConfig::default()
                }),
                generator: Some(crate::js::generator::JsGeneratorConfig {
                    minify: Some(true),
                    ..Default::default()
                }),
                ..JsMinifyApiOptions::default()
            };
            let output = minify_js(
                "export function f(){function fn(){g()}/* #__NOINLINE__ */(fn())}",
                options,
            );
            assert!(!has_error(&output));
            assert!(output.code.contains("function fn()"));
            assert_eq!(
                output.code.contains("#__NOINLINE__"),
                comments == Some(CommentsOption::All)
            );
        }
    }

    #[test]
    fn property_mangling_regex() {
        let output = minify_js("export const a = { _b: 1 };", property_regex("(?=_)"));
        assert!(has_error(&output));
        assert!(output.code.is_empty());

        let output = minify_js("export const a = { _b: 1 };", property_regex("^_"));
        assert!(!has_error(&output));
        assert!(!output.code.contains("_b"));

        let mut exclude_invalid = property_regex("^_");
        if let Some(BoolOr::Options(mangle)) = exclude_invalid
            .minifier
            .as_mut()
            .and_then(|m| m.mangle.as_mut())
            && let Some(props) = mangle.props.as_mut()
        {
            props.exclude_regex = Some("(?=_)".into());
        }
        let output = minify_js("export const a = { _b: 1 };", exclude_invalid);
        assert!(has_error(&output));
        assert!(output.code.is_empty());

        let mut exclude_valid = property_regex("^_");
        if let Some(BoolOr::Options(mangle)) = exclude_valid
            .minifier
            .as_mut()
            .and_then(|m| m.mangle.as_mut())
            && let Some(props) = mangle.props.as_mut()
        {
            props.exclude_regex = Some("^__".into());
        }
        let output = minify_js("export const a = { _b: 1, __c: 2 };", exclude_valid);
        assert!(!has_error(&output));
        assert!(!output.code.contains("_b") && output.code.contains("__c"));
    }

    #[test]
    fn parser_options() {
        use crate::js::parser::{JsParserConfig, JsSourceType};

        let compact = |filename: Option<&str>, parser: Option<JsParserConfig>| JsMinifyApiOptions {
            filename: filename.map(Into::into),
            parser,
            generator: Some(crate::js::generator::JsGeneratorConfig {
                minify: Some(true),
                ..Default::default()
            }),
            ..JsMinifyApiOptions::default()
        };
        let with_source_type = |source_type| {
            Some(JsParserConfig {
                source_type: Some(source_type),
                ..Default::default()
            })
        };

        let iife = "(() => { 'use strict'; a(); })();";
        let output = minify_js(iife, compact(None, None));
        assert!(!has_error(&output));
        assert_eq!(output.code, "(()=>{\"use strict\";a()})();");

        let output = minify_js(iife, compact(Some("bundle.js"), None));
        assert!(!has_error(&output));
        assert_eq!(output.code, "(()=>{\"use strict\";a()})();");

        let output = minify_js(iife, compact(Some("bundle.mjs"), None));
        assert!(!has_error(&output));
        assert_eq!(output.code, "a();");

        let output = minify_js(
            iife,
            compact(Some("bundle.mjs"), with_source_type(JsSourceType::Script)),
        );
        assert!(!has_error(&output));
        assert_eq!(output.code, "(()=>{\"use strict\";a()})();");

        let output = minify_js(
            iife,
            compact(Some("bundle.js"), with_source_type(JsSourceType::Module)),
        );
        assert!(!has_error(&output));
        assert_eq!(output.code, "a();");

        let sloppy = "var x = { a: 1 }; with (x) { f(a); }";
        let output = minify_js(sloppy, compact(Some("bundle.js"), None));
        assert!(!has_error(&output));
        assert!(output.code.contains("with("));

        let output = minify_js(
            sloppy,
            compact(
                Some("bundle.js"),
                Some(JsParserConfig {
                    source_type: Some(JsSourceType::Module),
                    semantic_errors: Some(true),
                    ..Default::default()
                }),
            ),
        );
        assert!(has_error(&output));

        let output = minify_js("let a = 1; let a = 2;", compact(None, None));
        assert!(!has_error(&output));

        let output = minify_js(
            "let a = 1; let a = 2;",
            compact(
                None,
                Some(JsParserConfig {
                    semantic_errors: Some(true),
                    ..Default::default()
                }),
            ),
        );
        assert!(has_error(&output));

        let output = minify_js(
            "/* #__PURE__ */ foo();",
            compact(
                None,
                Some(JsParserConfig {
                    comments: Some(CommentsOption::None),
                    ..Default::default()
                }),
            ),
        );
        assert!(!has_error(&output));
        assert_eq!(output.code, "foo();");
    }

    #[test]
    fn generator_minify_default() {
        let output = minify_js(
            "export function add(first, second) { return first + second; }",
            JsMinifyApiOptions::default(),
        );
        assert!(!has_error(&output));
        assert_eq!(output.code, "export function add(n,r){return n+r}");

        let pretty = minify_js(
            "export function add(first, second) { return first + second; }",
            JsMinifyApiOptions {
                generator: Some(crate::js::generator::JsGeneratorConfig {
                    minify: Some(false),
                    ..Default::default()
                }),
                ..JsMinifyApiOptions::default()
            },
        );
        assert!(!has_error(&pretty));
        assert!(pretty.code.contains('\n'));
    }
}
