use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// AST optimization options. These do not control code generation.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct MinifierOptions {
    /// Compression settings. `None` disables all compression.
    pub compress: Option<CompressOptions>,
    /// Mangling settings, which shorten the names of local bindings. The
    /// bindings that `eval` or a `with` statement can see keep their names.
    /// `None` disables mangling. In JSON, `true` selects the default settings
    /// and `false` disables mangling. Enabled by default.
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

/// Settings for name mangling. Mangling also shortens the private names of
/// classes, such as `#value` to `#a`, unless the program reads `eval`, which
/// can read them.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct MangleOptions {
    /// Keep the names of classes, and of the bindings and property keys that
    /// give their names to anonymous classes, as in `const a = class {}` and
    /// `{ a: class {} }`. A class's `name` property reads its name. Compression still removes the unused names
    /// of class expressions, and moves anonymous classes out of the bindings
    /// that name them, unless `CompressOptions::keep_classnames` is set too.
    /// Disabled by default.
    pub keep_classnames: bool,
    /// Keep the names of function declarations and expressions, and of the
    /// bindings and property keys that give their names to anonymous
    /// functions and methods, as in `const a = () => {}`, `{ a: () => {} }`,
    /// and `class { a() {} }`, also private names, as in `class { #a() {} }`.
    /// A function's `name` property reads its name.
    /// Compression still removes the unused names of function expressions
    /// and the names of function declarations that move to their use, and
    /// moves anonymous functions out of the bindings that name them, unless
    /// `CompressOptions::keep_fnames` is set too. Disabled by default.
    pub keep_fnames: bool,
    /// Property mangling settings. `None` keeps property names. In JSON,
    /// `true` selects the default settings and `false` keeps property names.
    /// Disabled by default.
    #[serde(
        alias = "properties",
        deserialize_with = "deserialize_bool_or",
        serialize_with = "serialize_bool_or"
    )]
    pub props: Option<PropertyMangleOptions>,
    /// Names that are never mangled and that mangled names never take.
    /// Empty by default.
    pub reserved: Vec<String>,
    /// Shorten the names of top-level bindings too. Exported bindings keep
    /// their names. Enable it only when no other code reads or writes the
    /// top-level names of a script, neither other scripts nor properties of
    /// the global object, such as `globalThis.a`. Disabled by default.
    pub toplevel: bool,
}

/// Settings for property name mangling, which renames the property names
/// that the program reads and writes through static names, such as `b` in
/// `a.b`, `{ b: 1 }`, `class { b() {} }`, `const { b } = a`, `"b" in a`,
/// `Object.defineProperty(a, "b", c)`, the other `Object` and `Reflect`
/// functions that take a property name, such as `Reflect.get(a, "b")`, also
/// through `globalThis.Reflect` and a variable that holds `Reflect`, as
/// `reflect` in `const reflect = Reflect`, and through a variable that holds
/// one, as `get` in `const get = Reflect.get` and `read` in
/// `const read = get`,
/// `a.hasOwnProperty("b")`, `a.propertyIsEnumerable("b")`,
/// `a.__lookupGetter__("b")` and the other legacy accessor methods, also
/// through `call` and a variable that holds the method of
/// `Object.prototype`, as `hasOwn.call(a, "b")` for
/// `const hasOwn = {}.hasOwnProperty`, `has(a, "b")` for
/// `const has = Function.call.bind(hasOwn)`, `has("b")` for
/// `const has = Function.call.bind(hasOwn, a)` and `const has = hasOwn.bind(a)`,
/// and `get(a, "b")` for `const get = Reflect.get.bind(Reflect)`, and the
/// replacer array of
/// `JSON.stringify(a, ["b"])`, also through a conditional expression, a
/// spread, as in `[...keys]`, and a variable that only the array is
/// assigned to, as `keys` in `const keys = ["b"]`. The names of such an array that other code reads
/// too, as in `keys.includes("b")`, are kept. When the program defines a
/// method of one of these names itself, also by name, as in
/// `Object.defineProperty(c, "hasOwnProperty", d)`, the names that calls
/// such as `a.hasOwnProperty("b")` and `c.hasOwnProperty.call(a, "b")` pass
/// are kept, because the method can compare them as strings.
///
/// As in terser, this is only safe for programs that never compute a
/// property name, such as `a[name]`, for a mangled name, and never read one
/// from data, such as parsed JSON. Names that a property of an undeclared
/// global or of an import reads, such as `b` in `window.b` or in `ns.b` for
/// `import * as ns from "a"` and `import("a").then(ns => ns.b)`, also
/// through a class that extends one, its
/// instances and subclasses, and `this` and `super` in it, and through the
/// top-level `this` of a script, are kept unless
/// `undeclared` is set, and so are
/// the names of DOM and JavaScript builtin properties and the names that a
/// `with` statement can look up on its object.
///
/// Other names of objects that the program exchanges with external code are
/// mangled too, as in terser, and must be kept with `reserved` or `regex`:
/// the keys of objects that the program passes to, returns to, or assigns
/// for external code, as `b` in `lib.f({ b: 1 })` and in
/// `module.exports = { b }`, the methods of a class that overrides an
/// external class, as `componentDidMount` in
/// `class extends Component { componentDidMount() {} }`, and the keys that
/// the program destructures from values that external code passes to its
/// callbacks, as `b` in `lib.load().then(({ b }) => b)`. The module
/// namespace that `import("a").then` passes to its callback is not such a
/// value: its names are kept.
///
/// Each minification chooses the names from its own input, and no name
/// cache carries them to another one. Code that is minified separately but
/// shares objects, such as the chunks of one application, can therefore get
/// different names for the same property; minify such code together or keep
/// the shared names with `reserved`.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct PropertyMangleOptions {
    /// Mangle the names of DOM and JavaScript builtin properties too.
    /// `constructor` and `__proto__`, which have a meaning in syntax, are
    /// still kept. Disabled by default.
    pub builtins: bool,
    /// Keep every name that is written quoted somewhere, as in `a["b"]`,
    /// `{ "b": 1 }`, `"b" in a`, or `Object.defineProperty(a, "b", c)`.
    /// Disabled by default.
    pub keep_quoted: bool,
    /// A regular expression in the syntax of the `regex` crate. Only names
    /// that it matches are mangled, such as `^_` for names that start with an
    /// underscore. All names when absent. A pattern that does not compile
    /// mangles no name; `PropertyMangleOptions::regex_error` reports it.
    pub regex: Option<String>,
    /// Property names that are never mangled. Empty by default.
    pub reserved: Vec<String>,
    /// Mangle the names that properties of undeclared globals read too, such
    /// as `b` in `window.b`, `const { b } = window`, and `"b" in window`,
    /// and of `import.meta`, imports, and `import()` results, also through a
    /// variable that one initializes, assigns, or destructures, also as a
    /// default value, as `app` in `const { app } = require("electron")` and
    /// `fs` in `function f(fs = require("fs")) {}`, of the module namespace
    /// that `import("a").then` passes to its callback, of the elements that
    /// `for-of` reads from one, of a class that extends one, its instances
    /// and subclasses, and `this` and `super` in it, as `b` in
    /// `class extends Base { a() { super.b() } }`, and of the top-level
    /// `this` of a script. Disabled by default.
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

/// Settings for the compression visitor.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct CompressOptions {
    /// Shorten arrow functions whose body only returns a value, such as
    /// `(a) => { return a.b; }` to `(a) => a.b`, and replace such methods of
    /// object literals with arrow functions, such as `{ a(b) { return b; } }`
    /// to `{ a: (b) => b }`, when they do not read `this`, `arguments`,
    /// `super`, or `new.target`. Methods are kept without `keep_fargs`.
    /// Enabled by default.
    pub arrows: bool,
    /// Remove empty statements, merge blocks that declare no block-scoped
    /// names into the enclosing statement list, and replace a block body,
    /// such as the body of an `if` or a loop, with its only statement. The
    /// block body of a `do` loop is kept. Enabled by default.
    pub blocks: bool,
    /// Shorten boolean expressions: `true` to `!0` and `false` to `!1`.
    /// Where only the truthiness of a value is used, as in an `if` test,
    /// `!!a` becomes `a`. Negations take their shortest form, such as
    /// `!(a || b)` to `!a && !b` and `!a || b()` to `a && b()` for an unused
    /// value, and a conditional expression with a boolean branch becomes a
    /// logical expression, such as `a ? !1 : b` to `!a && b`. Enabled by
    /// default.
    pub booleans: bool,
    /// Move the value of a local variable that is read once into the read,
    /// and remove the declaration, as in `var a = f(); return a.b` to
    /// `return f().b`. Move an assignment to a local variable into the read
    /// that follows it, as in `a = f(), a.b()` to `(a = f()).b()`. Such a
    /// value moves past statements and other code only when they cannot
    /// observe or change the move, such as declarations without
    /// initializers, function declarations, and reads of local variables
    /// that nothing assigns. With `pristine_globals`, reads of standard
    /// globals that the program does not assign, such as `Object` and `Math`,
    /// and of the static properties of some of them, such as `Object.assign`,
    /// count as such reads too, unless the program can change those
    /// properties, as in `Object.assign = a`, lets the global escape, as in
    /// `const O = Object`, or uses `eval` or `with`. A value without side effects, such as an array
    /// literal or a function expression, can also move past other code,
    /// but not into a branch, a loop, or a function. An anonymous function
    /// or class that moves does not take its `name` from the variable. It
    /// takes the name of its new position, if any, or the empty string: in
    /// `var C = class {}; return new C()`, `constructor.name` becomes `""`,
    /// and in `var f = function () {}; return { k: f }`, the `name` of `k`
    /// becomes `"k"`. A value with comments in the AST stays, and so does a
    /// value whose declaration follows a `/* #__PURE__ */` or
    /// `/* #__NO_SIDE_EFFECTS__ */` annotation, because the comments would
    /// print in front of the code that takes the value. A function or an
    /// arrow function does not move to a call annotated with
    /// `/*@__NOINLINE__*/` or `/*#__NOINLINE__*/`. Enabled by default.
    pub collapse_vars: bool,
    /// Shorten comparisons: `===` to `==` when both operands have the same
    /// type, as in `typeof a === "b"` and `"a" === (b ? "c" : "d")`, and
    /// `!(a == b)` to `a != b`. `!(a < b)` becomes `a >= b` only when both
    /// operands are strings. A check for both `null` and `undefined` of a
    /// local binding becomes one loose comparison, such as
    /// `a === null || a === void 0` to `a == null`. Like terser and swc, this
    /// assumes that the binding does not hold `document.all`, which is
    /// loosely equal to `null`. A constant compared with a `typeof` result
    /// moves to the left, as in `"b" == typeof a`, which compresses better.
    /// Enabled by default.
    pub comparisons: bool,
    /// Change `const` declarations to `let` when nothing assigns their
    /// bindings, such as `const a = 1` to `let a = 1`, so they print shorter
    /// and can join adjacent `let` declarations. Exported declarations,
    /// declarations in the global scope of a script, which another script
    /// can assign, and bindings that `eval` or a `with` statement can see are
    /// kept. Enabled by default.
    pub const_to_let: bool,
    /// Rewrite `if` statements whose branches are expressions or returns
    /// as expressions, such as `if (a) b()` to `a && b()`, `if (a) b(); else
    /// c()` to `a ? b() : c()`, and `if (a) return b; else return c` to
    /// `return a ? b : c`. Join the tests of nested `if` statements, remove
    /// empty branches, and shorten conditional expressions, such as
    /// `!a ? b : c` to `a ? c : b`, `a ? b : a` to `a && b` for a local
    /// `a`, and `a ? b = c : b = d` to `b = a ? c : d` for a local `b`. An
    /// anonymous function or class in `c` or `d` then gets no inferred
    /// `name`, so `keep_fnames` and `keep_classnames` keep such assignments.
    /// A test is negated when that prints shorter, as in
    /// `if (!a || !b) c(); else d()` to `a && b ? d() : c()`. An `else`
    /// after a branch that always jumps is removed, as in
    /// `if (a) return; else b()` to `if (a) return; b()`. Enabled by
    /// default.
    pub conditionals: bool,
    /// Remove `"use strict"` directives that have no effect: those in code
    /// that is already strict, such as a function in a strict function or a
    /// module, and repeated ones. Enabled by default.
    pub directives: bool,
    /// Remove code that a constant condition never runs, such as the
    /// branches of `if (0) a(); else b()` and `!0 ? a : b`, `!1 && a`, and
    /// `while (0) a()`. `var` names declared in removed code are kept. In a
    /// function or a block, the statements after a `return`, `throw`,
    /// `break`, or `continue`, also one in both branches of an `if`
    /// statement or in the branch that a constant test runs, are removed,
    /// except those that hoist a function or declare a name that other
    /// code uses. A kept anonymous function or class in a position that
    /// names it stays unnamed, as in `const a = 1 ? () => {} : b` to
    /// `const a = (0, () => {})`. Enabled by default.
    pub dead_code: bool,
    /// Constants that replace reads of unshadowed global names and of static
    /// property chains on them, such as `DEBUG` or `process.env.NODE_ENV`.
    /// A read is replaced when the traversal visits it, so folding and
    /// dead-code removal see the constant in the same pass, as in terser's
    /// `global_defs`. Writes, `delete` operands, the objects that they
    /// access, such as `a.b` in `a.b.c = 1`, are kept. A property chain is
    /// not replaced where it has an optional link, such as
    /// `process?.env.NODE_ENV`, but an optional link after it does not keep
    /// it, so `process.env.NODE_ENV?.length` becomes `"production"?.length`
    /// and `APP.a?.b` becomes `null.a?.b` for `APP` defined as `null`. A
    /// definition of `undefined`, `Infinity`, or `NaN` takes precedence over
    /// `global_defs`. Empty by default.
    pub defines: BTreeMap<String, DefineValue>,
    /// Replace calls of the unshadowed global `console`'s methods, such as
    /// `console.log(a)`, `console[a](b)`, and `console.log.call(console, a)`,
    /// with `void 0`. The arguments and computed method names are not
    /// evaluated, as in terser and swc. An optional chain that reads the
    /// result of such a call only through an optional link, such as
    /// `console?.log(a)?.b`, is replaced as a whole. Disabled by default.
    pub drop_console: bool,
    /// Remove `debugger` statements. Enabled by default.
    pub drop_debugger: bool,
    /// Fold operators applied to constants, such as `1 + 2` to `3` and
    /// `"a" + "b"` to `"ab"`, and template literals whose expressions are
    /// constants, such as `` `a${1}` `` to `"a1"`, when the result prints
    /// shorter. Enabled by default.
    pub evaluate: bool,
    /// Shorten the unshadowed global constants `undefined`, `Infinity`, and
    /// `NaN`. User-defined constants are set with `defines`. Enabled by
    /// default.
    pub global_defs: bool,
    /// Move a function declaration in a function body, a program, or a
    /// class static block before the expression statements and declarations
    /// that precede it, so they can join the statements after it. Function
    /// declarations in blocks are kept in place. Enabled by default.
    pub hoist_funs: bool,
    /// Replace `var` declarations in a function with assignments when that
    /// is shorter, and declare their names in the first `var` declaration
    /// of the function, such as `var a = 1; b(); var c = 2` to
    /// `var a = 1, c; b(), c = 2`. `for (var a in b)` becomes `for (a in b)`
    /// the same way. Declarations in statement lists are replaced only with
    /// `join_vars`. This usually makes gzip output larger. Disabled by
    /// default.
    pub hoist_vars: bool,
    /// Shorten returns: `if (a) return b; return c` to `return a ? b : c`,
    /// and `return void 0` to `return`. Remove a `return;` that ends a
    /// function, a `continue;` that ends a loop body, and a `break;` that ends
    /// the last case of a `switch` statement, and move the
    /// statements after `if (a) return;` at the end of a function into
    /// `if (!a)`, and those after `if (a) { b(); continue; }` at the end of
    /// a loop body into its `else` branch. At the end of a function,
    /// `return a ? void 0 : b` becomes `if (!a) return b`, and
    /// `if (a) return b; if (c) return d; e()` becomes
    /// `return a ? b : c ? d : void e()`. An async generator awaits the
    /// value of `return a` but not `return;`, so in an async generator a
    /// `return` of `undefined` is not added or removed. Enabled by default.
    pub if_return: bool,
    /// Remove the trailing parameters of a function expression that is
    /// called immediately when they are unused, or when they receive no
    /// argument and nothing assigns them, such as `undefined` in
    /// `(function (a, undefined) {})(b)`. The reads of such a parameter are
    /// replaced with `void 0` when the output does not get longer. The
    /// function's `length` is not observable unless it reads its own name or
    /// `arguments`, which keeps its parameters. Enabled by default.
    pub iife_params: bool,
    /// Replace a call of a function expression, or of a local function that
    /// `reduce_funcs` moves to the call, whose body only returns a value with
    /// the value, as in `(function (a) { return a.b; })(c)` to `c.b`. Each
    /// parameter must be read at most once, outside nested functions and
    /// classes, or twice when a rewrite removes one read, as `a ? a : b` to
    /// `a || b`. Its argument must be a constant or a read of a local
    /// variable that nothing assigns, which cannot change when it moves. A
    /// function that reads `this`,
    /// `arguments`, `super`, or `new.target`, or is async or a generator,
    /// stays, and so does a call annotated with `/*@__NOINLINE__*/` or
    /// `/*#__NOINLINE__*/`. Reads of local variables that nothing assigns
    /// are found by `collapse_vars`. Enabled by default.
    pub inline: bool,
    /// Join adjacent `var`, `let`, or `const` declarations of the same kind,
    /// such as `var a; var b` to `var a, b`, and move `var` declarations into
    /// the initializer of a following `for` loop. In a function, also move
    /// the names of `var` declarations without initializers, and of `var`
    /// declarations in removed code, to the first `var` declaration of the
    /// function, such as `var a = 1; b(); var c` to `var a = 1, c; b()`.
    /// Enabled by default.
    pub join_vars: bool,
    /// Keep the unused names of class expressions, which `unused` removes
    /// otherwise, and keep anonymous classes in the bindings that name them,
    /// as in `const a = class {}`, which `collapse_vars` moves to their use
    /// otherwise. A class's `name` property reads its name. A value that
    /// folds to an anonymous class in such a position, as in `const a = b ??
    /// class {}` for a constant `b`, becomes `(0, class {})`, so it gets no
    /// name that the source does not give it. Mangling still shortens these
    /// names unless `MangleOptions::keep_classnames` is set too. Disabled by
    /// default, as in terser.
    pub keep_classnames: bool,
    /// Keep the unused trailing parameters of functions, which a function's
    /// `length` counts. When disabled, they are removed from every function
    /// that does not read `arguments`, except methods and setters. Enabled
    /// by default.
    pub keep_fargs: bool,
    /// Keep the unused names of function expressions, which `unused` removes
    /// otherwise, and the names of function declarations that `reduce_funcs`
    /// moves to their use. Anonymous functions stay in the bindings that
    /// name them, as in `const a = () => {}`, which `reduce_funcs` and
    /// `collapse_vars` move to their use otherwise. A function's `name`
    /// property reads its name. A value that folds or moves to an anonymous
    /// function in such a position, as in `const a = b ? () => {} : c` for a
    /// constant `b`, becomes `(0, () => {})`, so it gets no name that the
    /// source does not give it.
    /// Mangling still shortens these names unless `MangleOptions::keep_fnames`
    /// is set too. Disabled by default, as in terser.
    pub keep_fnames: bool,
    /// Shorten loops: `while (true)` to `for (;;)`, and `do a; while (true)`
    /// to `for (;;) a`. Move a leading `if (b) break;` into the loop test, as
    /// `while (a && !b)`, and turn `for (;;) { a; if (b) break; }` into `do {
    /// a } while (!b)`. Replace `do a; while (false)` with `a` when `a` has no
    /// labeled `break` or `continue`, and no unlabeled one that targets the
    /// loop. `while (a)` is kept, because it compresses better with gzip than
    /// `for (; a;)`. Enabled by default.
    pub loops: bool,
    /// Negate a function expression that an expression statement calls, so
    /// `(function(){})()` prints as `!function(){}()`. Enabled by default.
    pub negate_iife: bool,
    /// Assume that the program runs with the standard global constructors,
    /// and call those that behave the same with and without `new`, such as
    /// `new Error(a)` to `Error(a)`. This applies to `Array`, `Function`,
    /// `Object`, `Error` and its subclasses, and `RegExp` with a string
    /// pattern or string flags. A name is skipped when a binding, an
    /// assignment in the program, `eval`, or a `with` statement can change
    /// it. It also lets `collapse_vars` move values past reads of standard
    /// globals, such as `Object.assign`. Enabled by default.
    pub pristine_globals: bool,
    /// Shorten property names: `a["b"]` to `a.b`, and `{ "a": b }` to
    /// `{ a: b }`. Only ASCII names are converted. Enabled by default.
    pub properties: bool,
    /// Names of functions whose calls have no side effects, such as
    /// `invariant` or `Math.floor`. A call of one whose value is unused is
    /// replaced with the side effects of its arguments. As in terser, a callee
    /// matches by spelling, even when it reads a local binding. Optional calls
    /// such as `a?.b()`, calls with spread arguments, callees that `with` or
    /// direct `eval` can resolve to another binding, and callees that read a
    /// local binding that unused declaration removal can remove are kept. A
    /// call whose value is used, such as the initializer of an unused
    /// variable, is not removed. Empty by default.
    pub pure_funcs: Vec<String>,
    /// Move a local function that is referenced once to its reference:
    /// `function f(a){} f(b)` becomes `(function(a){})(b)`, and so does a
    /// binding initialized with a function or an arrow function. A function
    /// used once as a value, as in `a.b = f`, moves only when the use runs
    /// at most once each time the declaration runs, so the function is still
    /// created once. No function moves into a loop, to a use that 64
    /// functions or more would enclose, or to a call annotated with
    /// `/*@__NOINLINE__*/` or `/*#__NOINLINE__*/`, which is seen only when
    /// the parser keeps comments. A function with a `/* #__PURE__ */` or
    /// `/* #__NO_SIDE_EFFECTS__ */` annotation in its declaration, or right
    /// before it, stays, because the annotation would print in front of the
    /// statement of the use. The moved function loses its name, which is
    /// otherwise visible only through `.name` and `arguments.callee`.
    /// Enabled by default.
    pub reduce_funcs: bool,
    /// Replace the reads of a local binding that is initialized with a
    /// constant and never assigned with the constant, when the reads run
    /// after the initialization and the output gets shorter, and remove
    /// the declaration. With `evaluate`, a read that an equality comparison
    /// with a constant holds counts as free, because the comparison folds,
    /// as in `let a = "production"; if (a === "test") b()`. Enabled by
    /// default.
    pub reduce_vars: bool,
    /// Join adjacent expression statements with the comma operator, such as
    /// `a(); b()` to `a(), b()`, and move them into the leading expression of
    /// a following `if`, `return`, `throw`, `switch`, or `for` statement, or
    /// into the object of a following `for...in` loop. Enabled by default.
    pub sequences: bool,
    /// Remove computations whose values are unused and that have no side
    /// effects, such as the expression statement `1;`, the `a` in `(a, b())`
    /// for a declared `a`, and `x` in `void x`. Unknown properties, calls,
    /// and reads that can throw are kept. A call or `new` expression with a
    /// `/* @__PURE__ */` or `/* #__PURE__ */` annotation, which the parser
    /// keeps only with comments, has only the side effects of its arguments,
    /// so `/* #__PURE__ */ f(a())` becomes `a()`. With `unused`, an unused
    /// variable that such a call initializes is removed too, also when this
    /// option is disabled. The annotation of a removed expression
    /// is removed, so it cannot mark other code, and so is the annotation of
    /// a `new` expression, which the output cannot keep with the expression
    /// when compression moves code. A kept anonymous function or class in a
    /// position that names it stays unnamed, so `const a = (0, 1, () => {})`
    /// becomes `const a = (0, () => {})`. Enabled by default.
    pub side_effects: bool,
    /// Shorten `typeof a == "undefined"` to `"u" < typeof a`, and
    /// `typeof a != "undefined"` to `"u" > typeof a`: no other `typeof`
    /// result is greater than `"u"`. A local `var` binding that always holds
    /// a primitive is compared directly, as in `a === void 0`. Enabled by
    /// default.
    pub typeofs: bool,
    /// Optimize top-level bindings like local ones: remove unused top-level
    /// declarations and inline top-level constants. Exported bindings, and
    /// bindings that an `export { a }` specifier names, are kept. Enable it
    /// only when no other code reads or writes the top-level names of a
    /// script, neither other scripts nor properties of the global object,
    /// such as `globalThis.a`. Disabled by default.
    pub toplevel: bool,
    /// Remove unused local variables whose initializers have no side effects,
    /// unused local function and class declarations, and the unused names of
    /// function and class expressions; see `keep_fnames` and `keep_classnames`.
    /// Declarations whose only uses are in removed code are removed too.
    /// An unused variable whose initializer can have side effects is
    /// replaced with those side effects, as in `var a = f(), b = g()` to
    /// `var b = (f(), g())`, `var b = g(), a = f()` to `var b = g(); f()`,
    /// and `let a = f()` to `f()`. An unused class keeps only its heritage,
    /// as in `class A extends b.C {}` to `b.C`, when creating it runs no
    /// other code: no decorator, computed key that is not a constant, static
    /// initializer with side effects, or static block. Outside strict code,
    /// a class whose heritage runs code other than reads is kept, because
    /// the heritage runs as strict code, and so is a class whose heritage
    /// reads its name, as in `class C extends f(() => C) {}`. Like terser
    /// and swc, this assumes that the heritage is `null` or a constructor
    /// whose `prototype` property is an object or `null` and runs no code
    /// when it is read, as for a function or a class, but not for a bound
    /// function or a proxy with a `get` trap.
    /// A `var` variable that only plain assignments whose values are unused
    /// write, as in `a = f();`, is removed too, and each assignment is
    /// replaced with its value.
    /// The unused binding of a `catch` clause is removed, as in
    /// `catch (e) {}` to `catch {}`, which needs ES2019.
    /// Enabled by default.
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
