use std::{collections::BTreeMap, convert::Infallible};
#[cfg(feature = "bridge")]
use swc_next_ecma_ast::AstCtx;
#[cfg(feature = "bridge")]
use swc_next_ecma_semantic::{AnalyzeOptions, Semantic, analyze};

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{DUMMY_SP, Diagnostic, Lang, SourceType};
use swc_next_ecma_codegen::{Comments, Options as GeneratorOptions, SourceMap, generate};
use swc_next_ecma_parser::{NoTokenParserConfig, Options as ParserOptions, Parser};
use swc_next_ecma_semantic::{SyntaxChecks, check_syntax};
use swc_next_ecma_transformer_v1::{
    Transformer, TransformerOptions,
    decorators::{DecoratorOptions, DecoratorVersion},
    env::{Engine, EnvConfig, EnvOptions, EsVersion, Target, Version},
    es2022::ClassFieldsUseSetOptions,
    jsx::{JsxOptions, JsxRuntime as V1JsxRuntime, ReactRefreshOptions},
    module::{ImportInterop, ModuleOptions, ModuleType},
    polyfill::{PolyfillConfig, PolyfillMode, PolyfillOptions},
    typescript::{JsxImportOptions, TsImportExportAssignConfig, TypeScriptOptions},
};

use crate::{
    BoolOr,
    js::{CommentsOption, JsOutput, JsTransformApiOptions},
};

#[cfg(feature = "bridge")]
use super::bridge::js_plugin::{JsPluginRunner, PASS_FLAG_SEMANTIC, PluginPlan};
use super::{
    JsAssumptions, JsDecoratorConfig, JsDecoratorVersion, JsDynamicImport, JsFeature, JsModule,
    JsModuleConfig, JsModuleInterop, JsModuleType, JsPolyfillConfig, JsPolyfillMode,
    JsReactRefreshConfig, JsTarget, JsTransformerConfig, JsTypeScriptConfig, JsxConfig, JsxRuntime,
    enabled_options, has_errors,
};

fn target_diagnostic(error: swc_next_ecma_transformer_v1::env::TargetError) -> Diagnostic {
    let mut diagnostic = Diagnostic::error("Invalid transformer target", DUMMY_SP);
    diagnostic.help = Some(error.to_string().into());
    diagnostic
}

fn resolve_env(
    target: Option<&JsTarget>,
    features: Option<&BTreeMap<JsFeature, bool>>,
) -> Result<EnvOptions, Diagnostic> {
    let mut env = if let Some(target) = target {
        let target = to_v1_target(target)?;
        EnvConfig {
            target: Some(target),
            ..Default::default()
        }
        .to_env_options()
        .map_err(target_diagnostic)?
    } else {
        EnvOptions::default()
    };

    if let Some(features) = features {
        for (&feature, &enabled) in features {
            match feature {
                JsFeature::ExponentiationOperator => env.es2016.exponentiation = enabled,
                JsFeature::AsyncToGenerator => {
                    env.es2017.async_to_generator = enabled.then(Default::default);
                }
                JsFeature::AsyncGeneratorFunctions => {
                    env.es2017.async_generator_functions = enabled.then(Default::default);
                }
                JsFeature::ObjectRestSpread => {
                    env.es2018.object_rest_spread = enabled.then(Default::default);
                }
                JsFeature::OptionalCatchBinding => env.es2019.optional_catch_binding = enabled,
                JsFeature::ExportNamespaceFrom => env.es2020.export_namespace_from = enabled,
                JsFeature::NullishCoalescingOperator => {
                    env.es2020.nullish_coalescing = enabled.then(Default::default);
                }
                JsFeature::OptionalChaining => {
                    env.es2020.optional_chaining = enabled.then(Default::default);
                }
                JsFeature::LogicalAssignmentOperators => env.es2021.logical_assignments = enabled,
                JsFeature::ClassStaticBlock => env.es2022.static_blocks = enabled,
                JsFeature::ClassProperties => {
                    env.es2022.class_properties = enabled.then(Default::default);
                }
                JsFeature::PrivatePropertyInObject => env.es2022.private_in_object = enabled,
                JsFeature::DotallRegex => env.regexp.dot_all_regex = enabled,
                JsFeature::StickyRegex => env.regexp.sticky_regex = enabled,
                JsFeature::UnicodeRegex => env.regexp.unicode_regex = enabled,
                JsFeature::UnicodeSetsRegex => env.regexp.unicode_sets_regex = enabled,
            }
        }
    }

    Ok(env)
}

fn to_v1_target(target: &JsTarget) -> Result<Target, Diagnostic> {
    match target {
        JsTarget::Query(query) => {
            if matches!(query.as_str(), "es3" | "es5") {
                let mut diagnostic = Diagnostic::error("Unsupported transformer target", DUMMY_SP);
                diagnostic.help = Some(
                    format!(
                        "Unsupported ES edition `{query}`; supported editions are es2015–es2026 and esnext"
                    )
                    .into(),
                );
                return Err(diagnostic);
            }
            if let Ok(version) = query.parse::<EsVersion>() {
                Ok(Target::EsVersion(version))
            } else {
                Ok(Target::Browserslist(vec![query.clone()]))
            }
        }
        JsTarget::Queries(queries) => Ok(Target::Browserslist(queries.clone())),
        JsTarget::Engines(engines) => {
            let mut parsed = BTreeMap::new();
            for (name, version) in engines {
                let engine: Engine = name.parse().map_err(target_diagnostic)?;
                parsed.insert(engine, version.clone());
            }
            Ok(Target::Engines(parsed))
        }
    }
}

fn polyfill_diagnostic(error: swc_next_ecma_transformer_v1::env::TargetError) -> Diagnostic {
    let mut diagnostic = Diagnostic::error("Invalid polyfill configuration", DUMMY_SP);
    diagnostic.help = Some(error.to_string().into());
    diagnostic
}

fn resolve_polyfill(
    polyfill: Option<BoolOr<JsPolyfillConfig>>,
    default_target: Option<&JsTarget>,
) -> Result<Option<PolyfillOptions>, Diagnostic> {
    let config = match polyfill {
        None | Some(BoolOr::Bool(false)) => return Ok(None),
        Some(BoolOr::Bool(true)) => {
            let mut diagnostic = Diagnostic::error("Invalid polyfill configuration", DUMMY_SP);
            diagnostic.help = Some(
                "`polyfill` must be `false` or an object specifying `mode` and `coreJs`".into(),
            );
            return Err(diagnostic);
        }
        Some(BoolOr::Options(config)) => config,
    };

    let corejs: Version = config.core_js.parse().map_err(polyfill_diagnostic)?;
    let target = config.target.as_ref().map(to_v1_target).transpose()?;
    let default_target = default_target.map(to_v1_target).transpose()?;
    let mode = match config.mode {
        JsPolyfillMode::EntryGlobal => PolyfillMode::Entry,
        JsPolyfillMode::UsageGlobal => PolyfillMode::Usage,
    };

    PolyfillConfig {
        mode,
        corejs,
        target,
        proposals: config.proposals.unwrap_or(false),
        modules: config.modules.unwrap_or_default(),
    }
    .to_polyfill_options(default_target.as_ref())
    .map(Some)
    .map_err(polyfill_diagnostic)
}

pub(super) fn to_options(
    config: JsTransformerConfig,
    filename: Option<String>,
) -> Result<TransformerOptions, Diagnostic> {
    let mut env = resolve_env(config.target.as_ref(), config.features.as_ref())?;
    let assumptions = config.assumptions.unwrap_or_default();
    apply_assumptions(&mut env, assumptions);

    let jsx: Option<JsxOptions> = enabled_options(config.jsx);
    let module = config.module.map(to_module_options).unwrap_or_default();

    let set_public_fields = assumptions.set_public_class_fields.unwrap_or(false);
    let native_class_properties = !set_public_fields && env.es2022.class_properties.is_none();

    let mut typescript: Option<TypeScriptOptions> = enabled_options(config.typescript);
    if let Some(ts) = &mut typescript {
        ts.native_class_properties = native_class_properties;
        ts.import_export_assign_config = match module.r#type {
            ModuleType::Preserve => TsImportExportAssignConfig::EsNext,
            ModuleType::CommonJs | ModuleType::Amd | ModuleType::Umd | ModuleType::SystemJs => {
                TsImportExportAssignConfig::Preserve
            }
        };
    }

    let decorators: Option<DecoratorOptions> = enabled_options(config.decorators);
    if let Some(decorators) = decorators
        && decorators.metadata
        && decorators.version != DecoratorVersion::Legacy
    {
        let mut diagnostic = Diagnostic::error("Invalid decorator configuration", DUMMY_SP);
        diagnostic.help =
            Some("`decorators.metadata` requires `decorators.version` to be \"legacy\"".into());
        return Err(diagnostic);
    }

    let polyfill = resolve_polyfill(config.polyfill, config.target.as_ref())?;

    Ok(TransformerOptions {
        filename: config.filename.or(filename),
        decorators,
        env,
        jsx,
        typescript,
        module,
        polyfill,
    })
}

fn apply_assumptions(env: &mut EnvOptions, assumptions: JsAssumptions) {
    let ignore_function_length = assumptions.ignore_function_length.unwrap_or(false);
    if let Some(opts) = &mut env.es2017.async_to_generator {
        opts.ignore_function_length = ignore_function_length;
    }
    if let Some(opts) = &mut env.es2017.async_generator_functions {
        opts.ignore_function_length = ignore_function_length;
    }

    if let Some(opts) = &mut env.es2018.object_rest_spread {
        opts.no_symbol = assumptions.object_rest_no_symbols.unwrap_or(false);
        opts.set_property = assumptions.set_spread_properties.unwrap_or(false);
        opts.pure_getters = assumptions.pure_getters.unwrap_or(false);
    }

    if let Some(opts) = &mut env.es2020.nullish_coalescing {
        opts.no_document_all = assumptions.no_document_all.unwrap_or(false);
    }
    if let Some(opts) = &mut env.es2020.optional_chaining {
        opts.no_document_all = assumptions.no_document_all.unwrap_or(false);
        opts.pure_getter = assumptions.pure_getters.unwrap_or(false);
    }

    let set_public_fields = assumptions.set_public_class_fields.unwrap_or(false);
    let pure_getters = assumptions.pure_getters.unwrap_or(false);
    if set_public_fields {
        env.es2022.class_fields_use_set = Some(ClassFieldsUseSetOptions { pure_getters });
    }
    if let Some(opts) = &mut env.es2022.class_properties {
        opts.private_as_properties = assumptions.private_fields_as_properties.unwrap_or(false);
        opts.set_public_fields = set_public_fields;
        opts.constant_super = assumptions.constant_super.unwrap_or(false);
        opts.no_document_all = assumptions.no_document_all.unwrap_or(false);
        opts.pure_getter = pure_getters;
    }
}

impl From<JsTypeScriptConfig> for TypeScriptOptions {
    fn from(options: JsTypeScriptConfig) -> Self {
        Self {
            verbatim_module_syntax: options.verbatim_module_syntax.unwrap_or(false),
            jsx: JsxImportOptions {
                pragma: options.jsx_pragma,
                pragma_frag: options.jsx_pragma_frag,
            },
            ..Default::default()
        }
    }
}

fn to_module_type(module_type: JsModuleType) -> ModuleType {
    match module_type {
        JsModuleType::Preserve => ModuleType::Preserve,
        JsModuleType::CommonJs => ModuleType::CommonJs,
        JsModuleType::Amd => ModuleType::Amd,
        JsModuleType::Umd => ModuleType::Umd,
        JsModuleType::SystemJs => ModuleType::SystemJs,
    }
}

fn to_import_interop(interop: Option<JsModuleInterop>) -> ImportInterop {
    match interop.unwrap_or_default() {
        JsModuleInterop::Babel => ImportInterop::Swc,
        JsModuleInterop::Node => ImportInterop::Node,
        JsModuleInterop::None => ImportInterop::None,
    }
}

fn to_module_options(options: JsModule) -> ModuleOptions {
    match options {
        JsModule::Type(r#type) => ModuleOptions {
            r#type: to_module_type(r#type),
            ..Default::default()
        },
        JsModule::Config(JsModuleConfig::Preserve(_)) => ModuleOptions {
            r#type: ModuleType::Preserve,
            ..Default::default()
        },
        JsModule::Config(JsModuleConfig::CommonJs(config)) => ModuleOptions {
            r#type: ModuleType::CommonJs,
            import_interop: to_import_interop(config.interop),
            ignore_dynamic: matches!(config.dynamic_import, Some(JsDynamicImport::Preserve)),
        },
        JsModule::Config(JsModuleConfig::Amd(config)) => ModuleOptions {
            r#type: ModuleType::Amd,
            import_interop: to_import_interop(config.interop),
            ignore_dynamic: matches!(config.dynamic_import, Some(JsDynamicImport::Preserve)),
        },
        JsModule::Config(JsModuleConfig::Umd(config)) => ModuleOptions {
            r#type: ModuleType::Umd,
            import_interop: to_import_interop(config.interop),
            ..Default::default()
        },
        JsModule::Config(JsModuleConfig::SystemJs(_)) => ModuleOptions {
            r#type: ModuleType::SystemJs,
            ..Default::default()
        },
    }
}

impl From<JsxRuntime> for V1JsxRuntime {
    fn from(runtime: JsxRuntime) -> Self {
        match runtime {
            JsxRuntime::Classic => Self::Classic,
            JsxRuntime::Automatic => Self::Automatic,
        }
    }
}

impl From<JsxConfig> for JsxOptions {
    fn from(options: JsxConfig) -> Self {
        Self {
            runtime: Some(options.runtime.unwrap_or_default().into()),
            development: Some(options.development.unwrap_or(false)),
            source_self: Some(options.source_self.unwrap_or(false)),
            pure: options.pure,
            display_name: Some(options.display_name.unwrap_or(false)),
            import_source: options.import_source,
            pragma: options.pragma,
            pragma_frag: options.pragma_frag,
            throw_if_namespace: Some(options.throw_if_namespace.unwrap_or(true)),
            refresh: enabled_options(options.refresh),
            ..Default::default()
        }
    }
}

impl From<JsReactRefreshConfig> for ReactRefreshOptions {
    fn from(options: JsReactRefreshConfig) -> Self {
        let defaults = Self::default();
        Self {
            refresh_reg: options.refresh_reg.unwrap_or(defaults.refresh_reg),
            refresh_sig: options.refresh_sig.unwrap_or(defaults.refresh_sig),
            emit_full_signatures: options
                .emit_full_signatures
                .unwrap_or(defaults.emit_full_signatures),
        }
    }
}

impl From<JsDecoratorConfig> for DecoratorOptions {
    fn from(options: JsDecoratorConfig) -> Self {
        Self {
            version: match options.version.unwrap_or_default() {
                JsDecoratorVersion::V2023_11 => DecoratorVersion::V2023_11,
                JsDecoratorVersion::Legacy => DecoratorVersion::Legacy,
            },
            metadata: options.metadata.unwrap_or(false),
        }
    }
}

#[cfg(not(feature = "bridge"))]
trait JsPluginRunner {
    type Error;
}

struct NoJsPlugins;

#[cfg(feature = "bridge")]
impl JsPluginRunner for NoJsPlugins {
    type Error = Infallible;

    fn plan(&self) -> &PluginPlan {
        unreachable!("NoJsPlugins does not run plugin passes")
    }

    fn run_pass<'a>(
        &mut self,
        _pass_index: u32,
        _ast: &AstCtx<'a>,
        _semantic: Option<&Semantic<'a>>,
        _source: &'a str,
        _allocator: &'a Allocator,
    ) -> Result<AstCtx<'a>, Infallible> {
        unreachable!("NoJsPlugins does not run plugin passes")
    }
}

#[cfg(not(feature = "bridge"))]
impl JsPluginRunner for NoJsPlugins {
    type Error = Infallible;
}

#[cfg(feature = "bridge")]
fn run_plugin_pass<'a, R: JsPluginRunner>(
    runner: &mut R,
    pass_index: u32,
    semantic: Option<&Semantic<'a>>,
    ast: &AstCtx<'a>,
    source: &'a str,
    allocator: &'a Allocator,
) -> Result<AstCtx<'a>, R::Error> {
    use swc_next_allocator::vec::ArenaVec;

    let saved_comments = ast.comments().to_vec();
    let mut edited = runner.run_pass(pass_index, ast, semantic, source, allocator)?;
    if !saved_comments.is_empty() {
        let mut comments = ArenaVec::with_capacity_in(saved_comments.len(), allocator);
        comments.extend_from_slice_copy(&saved_comments);
        // SAFETY: Comments come from the same original `source`.
        unsafe { edited.ast_mut() }.set_attached_comments(comments);
    }
    Ok(edited)
}

/// Transform a source file using the v1 transformer pipeline.
pub fn transform_js(source: &str, options: JsTransformApiOptions) -> JsOutput {
    transform_js_inner::<true, NoJsPlugins>(source, options, None)
        .unwrap_or_else(|err| match err {})
}

#[cfg(feature = "bridge")]
pub(super) fn transform_js_with_plugins<R: JsPluginRunner>(
    source: &str,
    options: JsTransformApiOptions,
    runner: &mut R,
) -> Result<JsOutput, R::Error> {
    transform_js_inner::<true, R>(source, options, Some(runner))
}

#[doc(hidden)]
pub fn transform_js_recovering(source: &str, options: JsTransformApiOptions) -> JsOutput {
    transform_js_inner::<false, NoJsPlugins>(source, options, None)
        .unwrap_or_else(|err| match err {})
}

fn transform_js_inner<const RECOVERY: bool, R: JsPluginRunner>(
    source: &str,
    options: JsTransformApiOptions,
    #[cfg_attr(not(feature = "bridge"), allow(unused_mut))] mut plugin_runner: Option<&mut R>,
) -> Result<JsOutput, R::Error> {
    let mut output = JsOutput::default();

    // ======================= Options =======================
    let parser_options = options.parser.unwrap_or_default();
    let output_comments = options.comments.unwrap_or(CommentsOption::All);
    let lang = {
        let inferred = options.filename.as_deref().map(Lang::from_path);
        let explicit = parser_options.lang.map(Into::into);
        explicit.or(inferred).unwrap_or_default()
    };
    let transform = {
        let mut transform = options.transformer.unwrap_or_default();
        let typescript = BoolOr::Bool(lang.is_typescript());
        let jsx = BoolOr::Bool(lang.is_jsx());
        transform.typescript.get_or_insert(typescript);
        transform.jsx.get_or_insert(jsx);
        transform
    };

    // ======================= Parse =======================
    let allocator = Allocator::default();
    #[cfg(feature = "bridge")]
    let after_parse_allocator = Allocator::default();
    #[cfg(feature = "bridge")]
    let before_codegen_allocator = Allocator::default();
    let mut ast = {
        let jsx_enabled = !matches!(&transform.jsx, None | Some(BoolOr::Bool(false)));
        let typescript_enabled = !matches!(&transform.typescript, None | Some(BoolOr::Bool(false)));
        let amd_enabled = matches!(
            transform.module.map(JsModule::module_type),
            Some(JsModuleType::Amd)
        );
        let collect_pragmas = parser_options.comments.is_none()
            && (jsx_enabled || (typescript_enabled && lang.is_jsx()) || amd_enabled);
        let parser_comments = if collect_pragmas {
            CommentsOption::All
        } else {
            parser_options.comments.unwrap_or(output_comments)
        };
        let source_type = {
            let inferred = options.filename.as_deref().map(SourceType::from_path);
            let explicit = parser_options.source_type.map(Into::into);
            explicit.or(inferred).unwrap_or_default()
        };
        let parser_options = ParserOptions {
            source_type,
            lang,
            comments: parser_comments.into(),
            ..parser_options.into()
        };
        let parser = Parser::init(&allocator, source, parser_options, NoTokenParserConfig);
        let parsed = parser.parse();
        output.diagnostics.extend(parsed.diagnostics);
        if RECOVERY && has_errors(&output.diagnostics) {
            return Ok(output);
        }
        parsed.ast
    };

    // ======================= Analyze, Plugins, and Transform =======================
    let semantic_errors = parser_options.semantic_errors.unwrap_or(false);

    #[cfg(feature = "bridge")]
    let reuse_initial_analysis = {
        let first_pass_has_semantic = plugin_runner.as_deref().is_some_and(|runner| {
            let first_pass = runner.plan().after_parse().first();
            first_pass.is_some_and(|&flags| (flags & PASS_FLAG_SEMANTIC) != 0)
        });
        semantic_errors && first_pass_has_semantic
    };
    #[cfg(not(feature = "bridge"))]
    let reuse_initial_analysis = false;

    if semantic_errors && !reuse_initial_analysis {
        output
            .diagnostics
            .extend(check_syntax(&ast, SyntaxChecks::all()));
        if RECOVERY && has_errors(&output.diagnostics) {
            return Ok(output);
        }
    }

    #[cfg(feature = "bridge")]
    if let Some(runner) = plugin_runner.as_deref_mut() {
        let pass_count = runner.plan().after_parse().len();
        for index in 0..pass_count {
            let needs_semantic = (runner.plan().after_parse()[index] & PASS_FLAG_SEMANTIC) != 0;
            let mut analyzed = needs_semantic.then(|| {
                let check_syntax = if index == 0 && reuse_initial_analysis {
                    SyntaxChecks::all()
                } else {
                    SyntaxChecks::empty()
                };
                analyze(&ast, AnalyzeOptions { check_syntax })
            });
            if index == 0
                && reuse_initial_analysis
                && let Some(analyzed) = &mut analyzed
            {
                output.diagnostics.append(&mut analyzed.diagnostics);
                if RECOVERY && has_errors(&output.diagnostics) {
                    return Ok(output);
                }
            }
            let semantic = analyzed.as_ref().map(|res| res.semantic.semantic());
            ast = run_plugin_pass(
                runner,
                index as u32,
                semantic,
                &ast,
                source,
                &after_parse_allocator,
            )?;
        }
        if pass_count > 0 && semantic_errors {
            output
                .diagnostics
                .extend(check_syntax(&ast, SyntaxChecks::all()));
            if RECOVERY && has_errors(&output.diagnostics) {
                return Ok(output);
            }
        }
    }

    match to_options(transform, options.filename.clone()) {
        Ok(transform_options) => {
            let transformed = Transformer::transform(&mut ast, transform_options);
            output.diagnostics.extend(transformed.diagnostics);
            if plugin_runner.is_some() && RECOVERY && has_errors(&output.diagnostics) {
                return Ok(output);
            }
        }
        Err(diagnostic) => {
            output.diagnostics.push(diagnostic);
            return Ok(output);
        }
    }

    #[cfg(feature = "bridge")]
    if let Some(runner) = plugin_runner {
        let base_index = runner.plan().before_codegen_base_index();
        let pass_count = runner.plan().before_codegen().len();
        for offset in 0..pass_count {
            let needs_semantic = (runner.plan().before_codegen()[offset] & PASS_FLAG_SEMANTIC) != 0;
            let analyzed = needs_semantic.then(|| analyze(&ast, AnalyzeOptions::default()));
            let semantic = analyzed.as_ref().map(|res| res.semantic.semantic());
            ast = run_plugin_pass(
                runner,
                base_index + offset as u32,
                semantic,
                &ast,
                source,
                &before_codegen_allocator,
            )?;
        }
    }

    // ======================= Generate =======================
    {
        if output_comments == CommentsOption::None {
            // SAFETY: This AST remains owned by the transform call.
            unsafe { ast.ast_mut() }.clear_attached_comments();
        }
        let mut generator = GeneratorOptions::from(options.generator.unwrap_or_default());
        let source_map = options.source_map.unwrap_or(false);
        let filename = options.filename.as_deref().unwrap_or("input.js");
        generator.source_map_path = source_map.then(|| filename.into());
        generator.comments = if output_comments == CommentsOption::All {
            Comments::all()
        } else {
            Comments::none()
        };
        let generated = generate(&ast, generator);
        output.code = generated.code;
        output.map = generated.map.map(SourceMap::into_owned);
    }

    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::js::generator::JsGeneratorConfig;

    fn jsx_source_map(source: &str, jsx: JsxConfig) -> impl Fn(&str) -> (u32, u32) {
        let pure = jsx.pure.unwrap_or(true);
        let options = JsTransformApiOptions {
            filename: Some("input.tsx".into()),
            source_map: Some(true),
            transformer: Some(JsTransformerConfig {
                jsx: Some(BoolOr::Options(jsx)),
                ..Default::default()
            }),
            generator: Some(JsGeneratorConfig {
                minify: Some(true),
                ..Default::default()
            }),
            ..Default::default()
        };
        let output = transform_js(source, options);
        assert!(output.diagnostics.is_empty());
        assert_eq!(output.code.contains("__PURE__"), pure);
        let map = output.map.unwrap();
        assert!(map.names.is_empty());
        let decoded =
            sourcemap::SourceMap::from_slice(map.to_json_string(None).as_bytes()).unwrap();

        // Minified ASCII output puts every call on the first line.
        move |needle: &str| {
            let column = output.code.find(needle).unwrap() as u32;
            let token = decoded.lookup_token(0, column).unwrap();
            assert!(token.has_source());
            token.get_src()
        }
    }

    #[test]
    fn jsx_source_maps() {
        let source = "<>\n  <A />\n  <B />\n</>";
        for pure in [true, false] {
            let automatic = JsxConfig {
                pure: Some(pure),
                ..Default::default()
            };
            let development = JsxConfig {
                development: Some(true),
                ..automatic.clone()
            };

            let original = jsx_source_map(source, automatic.clone());
            assert_eq!(original("_jsxs("), (0, 0));
            assert_eq!(original("_jsx(A"), (1, 2));
            assert_eq!(original("_jsx(B"), (2, 2));

            let original = jsx_source_map(source, development);
            assert_eq!(original("_jsxDEV(_Fragment"), (0, 0));
            assert_eq!(original("_jsxDEV(A"), (1, 2));
            assert_eq!(original("_jsxDEV(B"), (2, 2));

            let original = jsx_source_map("const v = <A {...props} key={k} />", automatic);
            assert_eq!(original("_createElement("), (0, 10));
        }
    }
}
