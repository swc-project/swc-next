//! Public configuration types for compression and name mangling.

use std::{
    collections::BTreeMap,
    hash::{Hash, Hasher},
    mem::discriminant,
};

/// AST optimization options (does not control code generation).
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct MinifierOptions {
    /// Compression settings. `None` disables compression. Enabled by default.
    pub compress: Option<CompressOptions>,
    /// Name mangling settings. `None` disables mangling. Enabled by default.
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
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct MangleOptions {
    /// Order generated names by input character frequency. Set to `false` to
    /// generate names in a fixed order (`a`, `b`, `c`, ...) across inputs.
    /// Enabled by default.
    pub char_freq: bool,
    /// Preserve class names (including bindings/keys naming anonymous classes).
    /// Pair with [`CompressOptions::keep_class_names`] to also keep them during
    /// compression. Disabled by default.
    pub keep_class_names: bool,
    /// Preserve function and method names (including bindings/keys naming
    /// anonymous functions and private methods). Pair with
    /// [`CompressOptions::keep_fn_names`] to also keep them during compression.
    /// Disabled by default.
    pub keep_fn_names: bool,
    /// Property mangling settings. `None` keeps property names. Disabled by
    /// default.
    pub props: Option<PropertyMangleOptions>,
    /// Names that are never mangled and never generated as mangled names.
    /// Empty by default.
    pub reserved: Vec<String>,
    /// Mangle top-level bindings too (exported names are always kept).
    /// Always enabled for a module, whose top-level bindings other code
    /// cannot see. For a script, enable only when no external code accesses
    /// top-level bindings. Disabled by default.
    pub top_level: bool,
}

impl Default for MangleOptions {
    fn default() -> Self {
        Self {
            char_freq: true,
            keep_class_names: false,
            keep_fn_names: false,
            props: None,
            reserved: Vec::new(),
            top_level: false,
        }
    }
}

/// Settings for opt-in regex-whitelisted property name mangling.
///
/// Renames statically referenced property keys, object/class keys,
/// destructuring keys, and (with `mangle_quoted`) quoted and `"b" in a`
/// string keys that match `regex` and do not match `exclude_regex`
/// (`constructor`, `__proto__`, numeric strings, and `reserved` are always
/// kept). Safe only when mangled names are never computed (`a[name]`) or
/// exchanged with external code; no name cache is shared across runs.
#[derive(Clone, Debug, Default, Eq, Hash, PartialEq)]
pub struct PropertyMangleOptions {
    /// Rust `regex` pattern selecting which property names are mangled (e.g.
    /// `^_`). An empty or invalid pattern mangles nothing; check
    /// [`Self::regex_error`].
    pub regex: String,
    /// Optional Rust `regex` pattern excluding property names that also match
    /// `regex` (e.g. `^__`). An invalid pattern mangles nothing; check
    /// [`Self::regex_error`].
    pub exclude_regex: Option<String>,
    /// Property names that are never mangled and never generated. Empty by
    /// default.
    pub reserved: Vec<String>,
    /// Also mangle quoted property keys and string keys (e.g. `a["b"]`,
    /// `{ "b": 1 }`, `"b" in a`). Disabled by default.
    pub mangle_quoted: bool,
}

impl PropertyMangleOptions {
    /// Returns the error message when `regex` or `exclude_regex` does not
    /// compile.
    pub fn regex_error(&self) -> Option<String> {
        if let Err(error) = regex::Regex::new(&self.regex) {
            return Some(error.to_string());
        }
        if let Some(pattern) = self.exclude_regex.as_deref()
            && let Err(error) = regex::Regex::new(pattern)
        {
            return Some(error.to_string());
        }
        None
    }
}

/// Settings for AST compression.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct CompressOptions {
    /// Newest ECMAScript edition compression can introduce (5 or an edition year).
    /// Defaults to 2019. Older targets keep newer syntax already present in the input.
    pub target: u16,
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
    /// side effects, comments, and `/* #__NOINLINE__ */`, and assumes that
    /// reads of global variables have no side effects. Enabled by default.
    pub collapse_vars: bool,
    /// Shorten comparisons: `===` to `==` for same-type operands, `!(a == b)`
    /// to `a != b`, `a === null || a === void 0` to `a == null`, and `typeof`
    /// constant operand order (`"b" == typeof a`). Assumes that no value is
    /// `document.all`, which is loosely but not strictly equal to `null`.
    /// Enabled by default.
    pub comparisons: bool,
    /// Rewrite `if` statements and conditional expressions to shorter forms
    /// (`if (a) b()` -> `a && b()`, `if (a) return b; else return c` ->
    /// `return a ? b : c`), including `?.`/`??` (ES2020) and logical
    /// assignments (ES2021). Enabled by default.
    pub conditionals: bool,
    /// Rewrite never-reassigned `const` declarations to `let` at ES2015+
    /// (excluding exports, global script bindings, and `eval`/`with` scopes).
    /// Enabled by default.
    pub const_to_let: bool,
    /// Remove code that never runs: branches whose condition is known to be
    /// truthy or falsy, loops whose condition is a falsy constant, and
    /// statements after jumps. The side effects of a removed condition and
    /// hoisted `var` names stay. Enabled by default.
    pub dead_code: bool,
    /// Global constants to substitute before folding (e.g. `DEBUG`,
    /// `process.env.NODE_ENV`). Takes precedence over `global_defs`. Empty by
    /// default.
    pub defines: BTreeMap<String, DefineValue>,
    /// Remove redundant `"use strict"` directives in already-strict code.
    /// Enabled by default.
    pub directives: bool,
    /// Replace unshadowed `console.*` calls with `void 0` without evaluating
    /// arguments. Disabled by default.
    pub drop_console: bool,
    /// Remove `debugger` statements. Enabled by default.
    pub drop_debugger: bool,
    /// Fold constant operator, string, array-join, `RegExp`, `Math`, and
    /// `Number` expressions, constant template literals, literal member reads,
    /// and compound self-assignments (`x = x + y` -> `x += y`). Enabled by
    /// default.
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
    /// Shorten returns, tail jumps, and adjacent identical `switch` cases
    /// (`if (a) return b; return c` -> `return a ? b : c`, `return void 0` ->
    /// `return`, trailing `return;`, `continue;`, and `break;`). Enabled by
    /// default.
    pub if_return: bool,
    /// Drop unused or unpassed IIFE parameters (including unused middle
    /// parameters) and unused pure call arguments. Enabled by default.
    pub iife_params: bool,
    /// Inline calls to single-return functions, void-body IIFEs, and trivial
    /// wrapper functions (`(function(a) { return a.b; })(c)` -> `c.b`).
    /// Respects `/* #__NOINLINE__ */`. Enabled by default.
    pub inline: bool,
    /// Join adjacent `var`/`let`/`const` declarations of the same kind, move
    /// `var` into a following `for` init, hoist uninitialized `var` names to
    /// the first `var` in a function, and, with `sequences` and
    /// `pristine_globals`, move following property assignments into an object
    /// literal initializer (`var o = {}; o.a = 1` -> `var o = { a: 1 }`).
    /// Enabled by default.
    pub join_vars: bool,
    /// Preserve class names during compression (disables removing unused class
    /// expression names and moving anonymous classes out of naming bindings).
    /// Disabled by default.
    pub keep_class_names: bool,
    /// Keep unused trailing function parameters (preserves `fn.length`). When
    /// disabled, drops them on functions that do not read `arguments`. Enabled
    /// by default.
    pub keep_fargs: bool,
    /// Preserve function names during compression (disables removing unused
    /// function expression names and moving anonymous functions out of naming
    /// bindings). Disabled by default.
    pub keep_fn_names: bool,
    /// Shorten loops (`while (true)` -> `for (;;)`, leading `if (b) break;`
    /// into the loop test, `do a; while (false)` -> `a`). Keeps `while (a)`
    /// for better gzip compression. Enabled by default.
    pub loops: bool,
    /// Negate IIFE expression statements (`(function(){})()` ->
    /// `!function(){}()`). Enabled by default.
    pub negate_iife: bool,
    /// Assume standard global constructors, built-in namespaces (`Math`,
    /// `Number`, `String`, `RegExp`, `console`), and built-in prototypes are
    /// unmodified to simplify builtin calls, remove unused `new Map()`,
    /// `new Set()`, `new WeakMap()`, and `new WeakSet()` without arguments
    /// (with a `target` of ES2015 or later) and unused `Object.keys` calls on
    /// object and array literals, and allow `collapse_vars` to move values past
    /// reads of the static properties of `Object`, `Array`, `Math`, `JSON`,
    /// `Number`, `String`, `Symbol`, `Reflect`, and `Promise`, and of the
    /// Console Standard methods of `console`. Enabled by default.
    pub pristine_globals: bool,
    /// Shorten ASCII string, canonical integer, and constant computed property
    /// keys (`a["b"]` -> `a.b`, `a["404"]` -> `a[404]`, `{ ["a"]: b }` ->
    /// `{ a: b }`). Enabled by default.
    pub properties: bool,
    /// Function names (matched by spelling) whose unused calls are replaced
    /// with only their arguments' side effects. Empty by default.
    pub pure_funcs: Vec<String>,
    /// Move single-use local functions to their only reference
    /// (`function f(a){} f(b)` -> `(function(a){})(b)`). Respects
    /// `/* #__NOINLINE__ */`. Enabled by default.
    pub reduce_funcs: bool,
    /// Inline never-reassigned local constants and `this` aliases
    /// (`var self = this`) when shorter and remove their declarations. Reads
    /// of top-level and exported `const` bindings also take their values when
    /// no longer than the name, and those declarations stay. Enabled by
    /// default.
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
    /// constants). Exported bindings are always kept. Always enabled for a
    /// module, whose top-level bindings other code cannot see. Disabled by
    /// default.
    pub top_level: bool,
    /// Remove unused local declarations, unused function/class expression
    /// names, unused `catch` bindings (ES2019), and write-only `var` and
    /// `let` bindings, preserving initializer side effects. With
    /// `side_effects`, a call of a local function that only returns a value,
    /// such as a bundler's lazy initializer helper, has no side effects of its
    /// own. Enabled by default.
    pub unused: bool,
}

impl Default for CompressOptions {
    fn default() -> Self {
        Self {
            target: 2019,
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
            keep_class_names: false,
            keep_fargs: true,
            keep_fn_names: false,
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
            top_level: false,
            unused: true,
        }
    }
}

impl CompressOptions {
    /// Settings that compress nothing, for a traversal that only mangles.
    pub(crate) fn disabled() -> Self {
        Self {
            target: 0,
            arrows: false,
            blocks: false,
            booleans: false,
            collapse_vars: false,
            comparisons: false,
            conditionals: false,
            const_to_let: false,
            dead_code: false,
            defines: BTreeMap::new(),
            directives: false,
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
            keep_class_names: false,
            keep_fargs: true,
            keep_fn_names: false,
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
            top_level: false,
            unused: false,
        }
    }
}

/// A constant value for [`CompressOptions::defines`].
#[derive(Clone, Debug)]
pub enum DefineValue {
    Null,
    Boolean(bool),
    Number(f64),
    String(String),
}

impl PartialEq for DefineValue {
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

impl Eq for DefineValue {}

impl Hash for DefineValue {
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
