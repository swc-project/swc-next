# Test suite

The suite checks SWC Next against Test262, TypeScript, Babel, SWC, and Prettier
fixtures, plus the [ECMAScript execution corpus](https://github.com/magic-akari/ecma-exec-conformance).

## Rust conformance

Run all commands from the workspace root. Set up the pinned fixtures before
running conformance.

```sh
./scripts/clone_fixtures.sh
cargo run --locked -p testsuite --bin conformance --profile conformance
```

The runner checks parsing, AST round trips, transforms, and minification.
Transform checks skip unsupported SWC settings and cases that require
diagnostics, source maps, or declarations. Minifier checks skip cases that use
mangling or lack reference output.

Check for mismatches even when the command succeeds by reviewing the generated
[snapshots](snapshots).

## JavaScript execution conformance

The Rust `conformance` command runs the pinned execution corpus with Node.js
from `.node-version`. It updates [codegen](snapshots/codegen_ecma_exec.snap),
[transform v1](snapshots/transform_v1_ecma_exec.snap),
[transform v2](snapshots/transform_v2_ecma_exec.snap),
[minifier](snapshots/minifier_ecma_exec.snap) and
[formatter](snapshots/formatter_ecma_exec.snap) snapshots. Each fixture counts
once per stage and passes when all configurations agree with the original.
Failures list the affected configurations. CI checks the snapshot diff.

Use `exec` for a read-only comparison. It exits with a nonzero status on
differences. Pass a trusted local checkout to try new cases. Use `--update`
to refresh all snapshots from the complete pinned corpus without filters.

```sh
cargo run --locked -p testsuite --bin exec -- --stage transform-v2 --target es2019 --filter optional-chaining --show-output
cargo run --locked -p testsuite --bin exec -- ../ecma-exec-conformance
cargo run --locked -p testsuite --bin exec --profile conformance -- --update
```

Both transformers run by default from ESNext through ES2015. Select v1 with
`--stage transform` (or `transform-v1`), v2 with `--stage transform-v2`, or both
with `--stage transform,transform-v2`. V2 uses the workspace helpers. V1 loads
helpers from the pinned SWC fixture. To try another SWC checkout for v1, set
`SWC_HELPERS_DIR` to its `packages/helpers/esm` directory.

Each fixture and each distinct output run in separate Node.js VM contexts.
The runner also checks normal and compact code generation, and compression
and mangling together and separately. Formatting uses Prettier defaults and
two variations that omit optional semicolons or arrow parameter parentheses.

A `.mjs` default export or `.cjs` module export can be plain data or a native
Promise that fulfills with it. Use strings, numbers, booleans, bigints, null,
undefined, arrays and plain objects with string keys. Keep the data acyclic.
Observe collections and class instances through their data, e.g. export
`[...map]` to check iteration order.

The runner uses `util.types.isPromise` to check whether both exports are
Promises or both are synchronous. It compares the data with
`util.isDeepStrictEqual`, preserving array holes, missing properties and
signed zero.

Catch expected exceptions in the fixture and export the observable result.
Uncaught exceptions, rejections and timeouts fail the check. The runner
defers TS and JSX and supports only self-contained programs.

Pair each fixture with a sidecar such as `case.mjs.json`. The `sources`,
`topics` and `features` arrays describe provenance and support `--filter`.
All selected stages run regardless of topic. Add
`"variants": [{"classFields": "assign"}]` only when assignment should match
the native export. Both `assign` and `define` force field lowering for an
additional transform check.

## Formatter conformance

Run `pnpm install` before the formatter or JavaScript suites. The
[formatter runner](src/bin/formatter.rs) updates [the reports](snapshots)
by default. To inspect a subset without rewriting reports, set
`PRETTIER_FILTER` to a fixture path substring.

```sh
cargo run --locked -p testsuite --bin formatter --profile conformance
PRETTIER_FILTER=mdx/ cargo run --locked -p testsuite --bin formatter --profile conformance -- --markdown
```

With no flags, the runner includes JavaScript and TypeScript and all the
suites below. Append `--` followed by one or more flags to restrict the run.

| Flags | Coverage |
| --- | --- |
| `--css`, `--scss`, `--less` | Individual stylesheet dialects |
| `--json` | JSON, JSONC and JSON.stringify |
| `--graphql` | GraphQL files, snippets and selections |
| `--markdown` | Markdown and MDX, including embedded code |
| `--markup` | All markup suites, also available as `--html`, `--vue`, `--angular`, `--astro` and `--svelte` |
| `--toml` | TOML documents from `prettier-plugin-toml` |
| `--yaml` | YAML streams and snippets |

### Reading a report

- **Whole documents** must match the stable reference exactly and remain
  unchanged on a second SWC pass. An input rejection counts as a failure.
  [Verified differences](src/formatter/divergences.rs) still count as
  mismatches. Rejected or unstable output cannot qualify as a known difference.
- **Selections** keep the original snapshot because formatting can shift
  offsets. The runner applies the edit and compares the complete file.
- **Migration from Prettier** is the share of stable whole-document
  references that SWC changes or rejects under the same options.
  Each whole document and option set counts once per suite, even if SWC
  rejected the original input. Intentional changes count here too.
  Selections, cursor requests and diagnostics without output are excluded.
  This metric is independent of the pass rate and second-pass check.

The native suites exclude cases that require
[file pragma hooks](../../npm/formatter-prettier-plugin/README.md#file-pragmas).
They still exercise markers in ordinary source. The
[plugin tests](../../npm/formatter-prettier-plugin/README.md#testing)
exercise these hooks in the Prettier host.

### Embedded languages and reference sources

| Suite | What the comparison covers |
| --- | --- |
| [JavaScript](snapshots/formatter_prettier_js.snap) and [TypeScript](snapshots/formatter_prettier_typescript.snap) | Prettier formats template bodies. SWC supplies the expressions and enclosing layout. |
| [Markdown and MDX](snapshots/formatter_prettier_markdown.snap) | Markdown uses Prettier guests for other languages and SWC for nested Markdown. MDX uses SWC for modules, JSX and fences. |
| HTML, Vue and Angular | Prettier snapshots with SWC's built-in formatters for embedded code. |
| Astro and Svelte | Input and output pairs from the upstream plugins. The [Svelte printer suite](snapshots/formatter_prettier_svelte-printer.snap) also checks already formatted files. |
| [TOML](snapshots/formatter_prettier_toml.snap) | Vitest snapshots from `prettier-plugin-toml` with the plugin's layout and quote preferences. The runner checks rejection of the malformed document separately. |

When replacing the Prettier fixtures, run
`node tasks/testsuite/scripts/prettier-stable.mjs` with the matching
package installed. The [reference data](snapshots/prettier-stable.json)
records changed results and marks nonconverging cases as `null`.
Those cases are excluded from both comparisons.

## Debug one case

Use `--filter` to select a single case.

```sh
cargo run -p testsuite --bin debug -- --runner parser --case test262 --filter '<unique substring>'
```

Run with `--help` for the supported runners and fixture suites.

## JavaScript and codec conformance

```sh
pnpm test:conformance
pnpm test:codec
```

ESTree checks the JavaScript AST against reference fixtures and builds the native
bindings. Codec runs through `testsuite --bin codec`, comparing the original Rust
AST with the AST restored after a JavaScript ESTree round trip (including spans
and literal spellings) and checking byte stability across repeated standalone
JavaScript encodes. Run `cargo run --locked -p testsuite --bin codec --profile conformance`
to update the codec snapshots directly.
