# Minifier fuzzer

Differential fuzzer for the [minifier](../../crates/swc_ecma_minifier). It runs
a program before and after minification and compares the console output and the
type of the thrown error. Run commands from the workspace root.

## How it works

- **Programs.** A seed gives one random program. The program terminates, does
  not depend on time or randomness, and prints its state with `console.log`.
  Getters, `valueOf` methods, and functions print when they run, so a change in
  the order of side effects is visible. The fuzzer can also check the `.js` and
  `.mjs` files of a directory.
- **Configurations.** Each program is minified with the defaults, with top-level
  optimization, and with two random sets of compression and mangling options.
- **Oracle.** The [QuickJS engine](../js_exec) runs each program. Error
  messages are hidden because they contain names that mangling changes. A
  finding is a panic, output that does not parse, different behavior, or
  different behavior after a second compression of the output.
- **Confirmation in Node.js.** A behavior difference counts only when Node.js
  shows it too and runs the original program the same way as QuickJS. Without
  this check, QuickJS defects cause most findings. A small sample of these is
  kept in `engine-only/`.
- **Reduction.** The fuzzer removes options that the failure does not need,
  then reduces the program while the same kind of failure remains.
- **Buckets.** Cases are grouped by kind, source type, and needed options (or
  panic location). Each bucket keeps at most `--max-shapes` cases with
  different token shapes.

## Usage

Build with the `conformance` profile. It catches panics and enables debug
assertions, which the `release` profile does not do.

```sh
cargo build -p minifier_fuzz --profile conformance
target/conformance/minifier_fuzz run --duration 600
```

Each new case is a directory under `target/minifier-fuzz/<bucket>/<shape>/`
with `input.js`, `options.json` in the minifier fixture format, `output.js`, and
`finding.json`. List buckets to skip, such as ones with an open issue, in
`target/minifier-fuzz/known.txt` (one name per line, `#` starts a comment).

```sh
# Print the program for a seed.
target/conformance/minifier_fuzz gen 42
# Check a file with an options.json, or with standard configurations.
# --node also reports whether Node.js reproduces a behavior difference.
target/conformance/minifier_fuzz check input.js --options options.json --node
# Reduce a file that fails with an options.json.
target/conformance/minifier_fuzz reduce input.js --options options.json --node
# Run a stored case in Node.js again and write node.json.
target/conformance/minifier_fuzz confirm target/minifier-fuzz/<bucket>/<shape>
# Check corpus files instead of generated programs.
target/conformance/minifier_fuzz run --corpus crates/swc_ecma_minifier/tests/fixtures
```

## Limitations

- The fuzzer does not test options that change the observable behavior by
  design (`dropConsole`, `pureFuncs`, `defines`) or property mangling.
- The source text of functions and classes, their `name` and `length`
  properties, and error messages are outside the comparison.
- Programs that print source text, time out, or reach the stack or memory
  limit of QuickJS are skipped.

## Testing

```sh
cargo test -p minifier_fuzz
```
