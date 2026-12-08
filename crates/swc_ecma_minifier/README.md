# swc_ecma_minifier

JavaScript AST optimization for SWC Next. Compression folds constant
expressions, removes branches that constant conditions never run and statements after
jumps, shortens
booleans, negations, and unshadowed global constants, shortens `typeof`
comparisons with `"undefined"`, inlines local constants, moves local functions
that are referenced once to their reference, replaces calls of functions that
only return a value with the value, and removes unused local
declarations, unused names of function and class expressions, and computations
whose values are unused and have no side effects. It rewrites `if` statements
and returns as shorter expressions and shortens comparisons, such as `===` to
`==` for operands of the same type and `a === null || a === void 0` to
`a == null`, and property names, such as `a["b"]` to
`a.b`. Arrow functions that only return a value lose their block body, such
as `() => { return a; }` to `() => a`, and such object methods that do not
read `this` become arrow functions. It calls global constructors whose result does not depend on `new`,
such as `new Error(a)`, without `new`; this assumes that the program does not
replace them. It shortens loops, such as `while (true)` to `for (;;)`, and
moves a leading `if (a) break;` into the loop test. It moves the value of a
local variable that is read once, and an assignment to a local variable, into
the read that follows, such as `var a = f(); return a.b` to `return f().b`. It
also joins adjacent statements: expression statements with the comma operator
and declarations of the same kind, and it removes empty statements, unneeded
blocks, `debugger` statements, and `"use strict"` directives in code that is
already strict. Opt-in options replace user-defined global
constants, such as `process.env.NODE_ENV`, before folding, and remove
`console` calls and the unused calls of functions that the options mark as
pure. When the parser keeps comments, calls annotated with
`/* #__PURE__ */` are removed when their values are unused, keeping the side
effects of their arguments. With `toplevel`, unused top-level declarations are
removed and top-level constants are inlined too. Function declarations move
before the statements they separate, and `const` declarations that nothing
assigns change to `let`.
Immediately called functions lose trailing parameters that are unused or
receive no argument. `var` declarations without initializers join the first
`var` declaration of their function, and the opt-in `hoist_vars` option also
replaces initialized ones with assignments when that is shorter. Mangling
shortens the names of local bindings, reuses names in inner scopes that do not
reference the outer binding, and builds names from the characters the rest of
the code uses most, which compresses better; top-level names are kept unless
the mangle option `toplevel` is set, and exported names are always kept. The
private names of classes are shortened too, such as `#value` to `#a`.
Opt-in property mangling renames property names, keeping the names of builtins
and of properties of undeclared globals and imports; like terser's, it is only
safe for code that never computes a mangled name, and the names of objects that
the code exchanges with external code must be reserved.

Use `Minifier::minify(&mut ast, options)` on a valid JavaScript Program AST.
Parsing, TypeScript/JSX lowering, and printing are separate operations. Print
with the code generator's `minify` option for compact output, and recompute
semantic analysis before querying the optimized AST.

See [minifier options](src/options.rs) for configuration. Bindings that `eval`
or a `with` statement can see keep their names and declarations; the rest of
the program is optimized as usual.

## Testing

Local [fixtures](tests/fixtures) check expected output and minification
stability; they do not compare runtime behavior or require external suites.
Each case has `input.js`, a manually maintained `output.js`, and optional
`options.json` for source type and minifier options. The stability check
minifies the output again without mangling, because names are chosen before
compression removes references.

Run from the workspace root:

```sh
cargo test -p swc_next_ecma_minifier --locked
cargo test -p swc_next_ecma_minifier --test fixtures -- preserve/script
```

## Output size

The [minify example](examples/minify.rs) minifies scripts with the default
options and checks that each output parses again:

```sh
cargo run --release -p swc_next_ecma_minifier --example minify -- target/minified tasks/benchmark/files/*.js
```

The [Minifier Output Size workflow](../../.github/workflows/minifier-size.yml)
compares the raw, gzip, and Brotli output sizes of the benchmark scripts between
the base and head revisions. It comments on a pull request or a pushed `main`
commit only when a size changed. When a later push removes the change, it updates
the existing pull request comment.
