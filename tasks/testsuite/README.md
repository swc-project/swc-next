# Test suite

The suite checks SWC Next against Test262, TypeScript, Babel, SWC, and Prettier
fixtures.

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
