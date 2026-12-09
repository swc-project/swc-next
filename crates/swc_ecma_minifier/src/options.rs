//! Public configuration types for compression and name mangling.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// AST optimization options (does not control code generation).
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct MinifierOptions {
    /// Compression settings. `None` disables compression. Enabled by default.
    pub compress: Option<CompressOptions>,
    /// Name mangling settings. `None` disables mangling; in JSON, `true` uses
    /// defaults and `false` disables it. Enabled by default.
    #[serde(
        deserialize_with = "deserialize_bool_or",
        serialize_with = "serialize_bool_or"
    )]
    pub mangle: Option<MangleOptions>,
}

impl Default for MinifierOptions {
    fn default() -> Self {
        Self {
            compress: Some(CompressOptions::default()),
            mangle: Some(MangleOptions::default()),
        }
    }
}

/// Settings for identifier and private-name mangling.
///
/// Shortens local bindings and class private names (such as `#value` to `#a`),
/// while keeping bindings visible to `eval` or `with`.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct MangleOptions {
    /// Preserve class names (including bindings/keys naming anonymous classes).
    /// Pair with [`CompressOptions::keep_classnames`] to also keep them during
    /// compression. Disabled by default.
    pub keep_classnames: bool,
    /// Preserve function and method names (including bindings/keys naming
    /// anonymous functions and private methods). Pair with
    /// [`CompressOptions::keep_fnames`] to also keep them during compression.
    /// Disabled by default.
    pub keep_fnames: bool,
    /// Property mangling settings. `None` keeps property names; in JSON, `true`
    /// uses defaults and `false` disables it. Disabled by default.
    #[serde(
        alias = "properties",
        deserialize_with = "deserialize_bool_or",
        serialize_with = "serialize_bool_or"
    )]
    pub props: Option<PropertyMangleOptions>,
    /// Names that are never mangled and never generated as mangled names.
    /// Empty by default.
    pub reserved: Vec<String>,
    /// Mangle top-level bindings too (exported names are always kept).
    /// Enable only when no external code accesses top-level bindings.
    /// Disabled by default.
    pub toplevel: bool,
}

/// Settings for property name mangling.
///
/// Renames statically accessed property names (dot access, object/class keys,
/// destructuring, `"b" in a`, `Object`/`Reflect` helpers, legacy
/// `Object.prototype` accessors, and `JSON.stringify` replacer arrays).
///
/// # Safety caveats
///
/// - Only safe when the program never computes a mangled property name
///   (`a[name]`) or reads it from external data (e.g. parsed JSON).
/// - Builtins, `with`-object lookups, and properties of undeclared globals or
///   imports are kept by default; other names exchanged with external code
///   must be listed in `reserved` or excluded with `regex`.
/// - No name cache is shared across separate minification runs; minify shared
///   chunks together or reserve shared property names.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct PropertyMangleOptions {
    /// Also mangle DOM and JavaScript builtin property names (`constructor`
    /// and `__proto__` are always kept). Disabled by default.
    pub builtins: bool,
    /// Keep any property name that appears quoted anywhere in the program
    /// (e.g. `a["b"]`, `{ "b": 1 }`). Disabled by default.
    pub keep_quoted: bool,
    /// Rust `regex` pattern restricting which property names are mangled (e.g.
    /// `^_`). Mangles all eligible names when `None`. An invalid pattern
    /// mangles nothing; check [`Self::regex_error`].
    pub regex: Option<String>,
    /// Property names that are never mangled. Empty by default.
    pub reserved: Vec<String>,
    /// Also mangle properties accessed on undeclared globals, `import.meta`,
    /// imports, `require()`/`import()` results, classes extending them, and
    /// top-level `this`. Disabled by default.
    pub undeclared: bool,
}

impl PropertyMangleOptions {
    /// Returns the error message when `regex` does not compile.
    pub fn regex_error(&self) -> Option<String> {
        let pattern = self.regex.as_deref()?;
        regex::Regex::new(pattern)
            .err()
            .map(|error| error.to_string())
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum BoolOr<T> {
    Bool(bool),
    Options(T),
}

/// Reads `true` as the default settings and `false` as `None`.
fn deserialize_bool_or<'de, D: Deserializer<'de>, T: Default + Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    Ok(match BoolOr::deserialize(deserializer)? {
        BoolOr::Bool(true) => Some(T::default()),
        BoolOr::Bool(false) => None,
        BoolOr::Options(options) => Some(options),
    })
}

fn serialize_bool_or<S: Serializer, T: Serialize>(
    options: &Option<T>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match options {
        Some(options) => options.serialize(serializer),
        None => serializer.serialize_bool(false),
    }
}

/// Settings for AST compression.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct CompressOptions {
    /// Shorten single-return arrow functions (`(a) => { return a.b; }` to
    /// `(a) => a.b`) and convert eligible object methods to arrow functions.
    /// Enabled by default.
    pub arrows: bool,
    /// Remove empty statements, unwrap single-statement block bodies (except
    /// `do` loops), and merge blocks without lexical declarations. Enabled by
    /// default.
    pub blocks: bool,
    /// Shorten booleans (`true` -> `!0`, `false` -> `!1`), truthiness contexts
    /// (`!!a` -> `a`), negations (`!(a || b)` -> `!a && !b`), and boolean
    /// conditionals (`a ? !1 : b` -> `!a && b`). Enabled by default.
    pub booleans: bool,
    /// Move single-use local variable initializers and assignments into the
    /// following read (`var a = f(); return a.b` -> `return f().b`). Respects
    /// side effects, comments, and `/* #__NOINLINE__ */`. Enabled by default.
    pub collapse_vars: bool,
    /// Shorten comparisons: `===` to `==` for same-type operands, `!(a == b)`
    /// to `a != b`, `a === null || a === void 0` to `a == null`, and `typeof`
    /// constant operand order (`"b" == typeof a`). Enabled by default.
    pub comparisons: bool,
    /// Rewrite never-reassigned `const` declarations to `let` (excluding
    /// exports, global script bindings, and `eval`/`with` scopes). Enabled by
    /// default.
    pub const_to_let: bool,
    /// Rewrite `if` statements and conditional expressions to shorter forms
    /// (`if (a) b()` -> `a && b()`, `if (a) return b; else return c` ->
    /// `return a ? b : c`, `!a ? b : c` -> `a ? c : b`). Enabled by default.
    pub conditionals: bool,
    /// Remove redundant `"use strict"` directives in already-strict code.
    /// Enabled by default.
    pub directives: bool,
    /// Remove unreachable branches of constant conditions and statements after
    /// jumps, keeping hoisted `var` names. Enabled by default.
    pub dead_code: bool,
    /// Global constants to substitute before folding (e.g. `DEBUG`,
    /// `process.env.NODE_ENV`). Takes precedence over `global_defs`. Empty by
    /// default.
    pub defines: BTreeMap<String, DefineValue>,
    /// Replace unshadowed `console.*` calls with `void 0` without evaluating
    /// arguments. Disabled by default.
    pub drop_console: bool,
    /// Remove `debugger` statements. Enabled by default.
    pub drop_debugger: bool,
    /// Fold constant operator expressions (`1 + 2` -> `3`, `"a" + "b"` ->
    /// `"ab"`) and constant template literals when shorter. Enabled by default.
    pub evaluate: bool,
    /// Shorten unshadowed global constants `undefined`, `Infinity`, and `NaN`.
    /// Enabled by default.
    pub global_defs: bool,
    /// Move function declarations in functions, programs, and static blocks
    /// before preceding statements so neighboring statements can join. Enabled
    /// by default.
    pub hoist_funs: bool,
    /// Hoist initialized `var` declarations into the first `var` of a function
    /// and leave assignments in place (`var a = 1; b(); var c = 2` ->
    /// `var a = 1, c; b(), c = 2`). Often increases gzip size. Disabled by
    /// default.
    pub hoist_vars: bool,
    /// Shorten returns and tail jumps (`if (a) return b; return c` ->
    /// `return a ? b : c`, `return void 0` -> `return`, trailing `return;`,
    /// `continue;`, and `break;`). Enabled by default.
    pub if_return: bool,
    /// Drop unused or unpassed trailing parameters of immediately invoked
    /// function expressions. Enabled by default.
    pub iife_params: bool,
    /// Inline calls to functions that only return a value
    /// (`(function(a) { return a.b; })(c)` -> `c.b`). Respects
    /// `/* #__NOINLINE__ */`. Enabled by default.
    pub inline: bool,
    /// Join adjacent `var`/`let`/`const` declarations of the same kind, move
    /// `var` into a following `for` init, and hoist uninitialized `var` names
    /// to the first `var` in a function. Enabled by default.
    pub join_vars: bool,
    /// Preserve class names during compression (disables removing unused class
    /// expression names and moving anonymous classes out of naming bindings).
    /// Disabled by default.
    pub keep_classnames: bool,
    /// Keep unused trailing function parameters (preserves `fn.length`). When
    /// disabled, drops them on functions that do not read `arguments`. Enabled
    /// by default.
    pub keep_fargs: bool,
    /// Preserve function names during compression (disables removing unused
    /// function expression names and moving anonymous functions out of naming
    /// bindings). Disabled by default.
    pub keep_fnames: bool,
    /// Shorten loops (`while (true)` -> `for (;;)`, leading `if (b) break;`
    /// into the loop test, `do a; while (false)` -> `a`). Keeps `while (a)`
    /// for better gzip compression. Enabled by default.
    pub loops: bool,
    /// Negate IIFE expression statements (`(function(){})()` ->
    /// `!function(){}()`). Enabled by default.
    pub negate_iife: bool,
    /// Assume standard global constructors are unmodified so `new Error(a)`
    /// becomes `Error(a)` and `collapse_vars` can move values past standard
    /// global reads. Enabled by default.
    pub pristine_globals: bool,
    /// Shorten ASCII string property keys (`a["b"]` -> `a.b`, `{ "a": b }` ->
    /// `{ a: b }`). Enabled by default.
    pub properties: bool,
    /// Function names (matched by spelling) whose unused calls are replaced
    /// with only their arguments' side effects. Empty by default.
    pub pure_funcs: Vec<String>,
    /// Move single-use local functions to their only reference
    /// (`function f(a){} f(b)` -> `(function(a){})(b)`). Respects
    /// `/* #__NOINLINE__ */`. Enabled by default.
    pub reduce_funcs: bool,
    /// Inline never-reassigned local constants when shorter and remove their
    /// declarations. Enabled by default.
    pub reduce_vars: bool,
    /// Join adjacent expression statements with the comma operator and fold
    /// them into leading expressions of following statements. Enabled by
    /// default.
    pub sequences: bool,
    /// Remove unused side-effect-free expressions and `/* #__PURE__ */` calls
    /// (keeping argument side effects). Enabled by default.
    pub side_effects: bool,
    /// Shorten `typeof a == "undefined"` to `"u" < typeof a` and
    /// `typeof a != "undefined"` to `"u" > typeof a`. Enabled by default.
    pub typeofs: bool,
    /// Optimize top-level bindings (remove unused declarations, inline
    /// constants). Exported bindings are always kept. Disabled by default.
    pub toplevel: bool,
    /// Remove unused local declarations, unused function/class expression
    /// names, unused `catch` bindings (ES2019), and write-only `var`s,
    /// preserving initializer side effects. Enabled by default.
    pub unused: bool,
}

impl Default for CompressOptions {
    fn default() -> Self {
        Self {
            arrows: true,
            blocks: true,
            booleans: true,
            collapse_vars: true,
            comparisons: true,
            conditionals: true,
            const_to_let: true,
            dead_code: true,
            defines: BTreeMap::new(),
            directives: true,
            drop_console: false,
            drop_debugger: true,
            evaluate: true,
            global_defs: true,
            hoist_funs: true,
            hoist_vars: false,
            if_return: true,
            iife_params: true,
            inline: true,
            join_vars: true,
            keep_classnames: false,
            keep_fargs: true,
            keep_fnames: false,
            loops: true,
            negate_iife: true,
            pristine_globals: true,
            properties: true,
            pure_funcs: Vec::new(),
            reduce_funcs: true,
            reduce_vars: true,
            sequences: true,
            side_effects: true,
            typeofs: true,
            toplevel: false,
            unused: true,
        }
    }
}

impl CompressOptions {
    /// Settings that compress nothing, for a traversal that only mangles.
    pub(crate) fn disabled() -> Self {
        Self {
            arrows: false,
            blocks: false,
            booleans: false,
            collapse_vars: false,
            comparisons: false,
            conditionals: false,
            const_to_let: false,
            dead_code: false,
            directives: false,
            defines: BTreeMap::new(),
            drop_console: false,
            drop_debugger: false,
            evaluate: false,
            global_defs: false,
            hoist_funs: false,
            hoist_vars: false,
            if_return: false,
            iife_params: false,
            inline: false,
            join_vars: false,
            keep_classnames: false,
            keep_fargs: true,
            keep_fnames: false,
            loops: false,
            negate_iife: false,
            pristine_globals: false,
            properties: false,
            pure_funcs: Vec::new(),
            reduce_funcs: false,
            reduce_vars: false,
            sequences: false,
            side_effects: false,
            typeofs: false,
            toplevel: false,
            unused: false,
        }
    }
}

/// A constant of `CompressOptions::defines`, written in JSON as `null`, a
/// boolean, a number, or a string.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(untagged)]
pub enum DefineValue {
    Null,
    Boolean(bool),
    Number(f64),
    String(String),
}
