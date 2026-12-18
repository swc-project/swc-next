# swc_ecma_minifier

JavaScript AST minification for SWC Next's flat AST.

The minifier provides compression (constant folding, dead-code and unused-binding
removal, expression and statement simplification, and opt-in global constant
replacement and pure-call removal) and name mangling (local bindings, class
private names, top-level bindings of modules, and opt-in top-level mangling for
scripts and property mangling). See the
[crate documentation](src/lib.rs) and [minifier options](src/options.rs) for
the supported optimizations and configuration.

## Usage

Call `Minifier::minify(&mut ast, options)` on a valid JavaScript Program AST.
Parsing, TypeScript/JSX lowering, and printing are separate operations: print
with the code generator's `minify` option for compact output, and recompute
semantic analysis before querying the optimized AST.

To minify JavaScript scripts from the workspace root with the default options
and verify that each output parses again:

```sh
cargo run --release -p swc_next_ecma_minifier --example minify -- target/minified tasks/benchmark/files/*.js
```

## Limitations

- Bindings visible to `eval` or a `with` statement keep their names and
  declarations; the rest of the program is optimized as usual.
- Opt-in property mangling is only safe when the program never computes a
  mangled property name, and property names exchanged with external code must be
  reserved.

## Testing

Local [fixtures](tests/fixtures) check expected output and minification
stability (each case has `input.js`, `output.js`, and optional `options.json`).
The stability check minifies the output again without mangling.

Run from the workspace root:

```sh
cargo test -p swc_next_ecma_minifier --locked
cargo test -p swc_next_ecma_minifier --test fixtures --locked
```
