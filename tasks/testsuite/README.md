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

Run `pnpm install` before running the formatter or JavaScript suites.

```sh
cargo run --locked -p testsuite --bin formatter --profile conformance
```

The runner compares JavaScript, TypeScript, JSON, JSONC, CSS, SCSS, Less, GraphQL, Markdown
(including MDX), HTML, Vue, Angular and YAML output against the pinned Prettier snapshots. Range
fixtures exercise the source and available AST range APIs and compare the complete
file after applying the edit. The runner checks source and AST output parity,
JS/TS parsing and comment retention, and whole-file idempotency. The
[divergence list](src/formatter/divergences.rs) tracks verified differences.

Whole-document comparisons use Prettier's stable output as the reference for
**Snapshot matched**, known differences and **Failed**. Selections keep their
original snapshots because edits can shift offsets.

**Migration from Prettier** counts how often SWC changes or rejects that stable
output with the same options. A lower rate means fewer changes during migration.
Each whole document and option set counts once per suite, including intentional
differences and cases where SWC rejects the original source. Selections, cursor
requests and diagnostics without reference text are excluded. This metric
does not affect the pass rate or the idempotence check on SWC's own output.

When upgrading Prettier, install the matching package and fixtures, then run
`node tasks/testsuite/scripts/prettier-stable.mjs` before conformance.
It formats each Jest reference until consecutive outputs agree and saves only
changes in [prettier-stable.json](snapshots/prettier-stable.json). A cycle or
ten passes without convergence produces `null`. The runner lists these cases
as excluded and omits them from both comparisons.

The native suites exclude cases that depend on `requirePragma`, `insertPragma`
or `checkIgnorePragma` from the pass rate. Prettier applies these options
through the [language plugins](../../npm/formatter-prettier-plugin/README.md#file-pragmas).
An input containing a marker without those options still exercises native formatting.

Append `-- --css`, `-- --scss` or `-- --less` for the
[CSS](snapshots/formatter_prettier_css.snap),
[SCSS](snapshots/formatter_prettier_scss.snap) or
[Less](snapshots/formatter_prettier_less.snap) report. Combine the flags to
run all three. Each document or range snapshot counts once for its
primary parser, including snippets and separate option variants. A pass
requires an exact match and, for whole documents, an unchanged second pass.
The reports list verified differences separately, including changes that
preserve Sass list types or Less selector names. They still count as
mismatches. Input rejections count as failures. Diagnostics without output
and cursor cases are excluded. Set `PRETTIER_FILTER=scss/map/` to inspect
matching differences without rewriting reports.

Append `-- --json` for the [JSON](snapshots/formatter_prettier_json.snap),
[JSONC](snapshots/formatter_prettier_jsonc.snap) and
[JSON.stringify](snapshots/formatter_prettier_json-stringify.snap) reports. Each whole-document
or range snapshot counts once for its primary parser. Whole documents must
also remain unchanged on a second pass. Input rejections count as failures.
The reports exclude diagnostics without formatted output.

For CSS in JS, GraphQL, HTML, Angular templates, and Markdown, the runner
registers the pinned Prettier JavaScript printer’s `embed` hook and guest plugins
with the native JS formatter. Node returns guest Docs with numbered slots. Rust
inserts its `${…}` Docs, selects the enclosing JS layout, and prints the result
at the fixture’s line width. The package tests exercise the Prettier host.

Append `-- --graphql` for the [GraphQL report](snapshots/formatter_prettier_graphql.snap).
It checks whole documents and selections, including inline snippets, and
verifies that formatting a whole document twice produces the same output.

Append `-- --markup` to run all markup suites. Use `--html`, `--vue` or
`--angular` for the core Prettier [HTML](snapshots/formatter_prettier_html.snap),
[Vue](snapshots/formatter_prettier_vue.snap) or
[Angular](snapshots/formatter_prettier_angular.snap) snapshots. These suites
use the native embedded formatters for whole documents and selections. Range
cases compare the entire file after applying the edit. Whole documents also
run a second pass. Cursor, diagnostic-only and internal expression snapshots
are outside this scope.

Use `--astro` and `--svelte` for the pinned plugins' [Astro](snapshots/formatter_prettier_astro.snap)
and [Svelte](snapshots/formatter_prettier_svelte.snap) input/output pairs.
`--svelte` also checks that [already formatted documents](snapshots/formatter_prettier_svelte-printer.snap)
remain unchanged. Both Svelte suites use the upstream default of four spaces.
The reports list excluded cases and their reasons separately. Set
`PRETTIER_FILTER=svelte/attribute-shorthand/` to inspect one difference
without rewriting reports.

Append `-- --yaml` for the [YAML report](snapshots/formatter_prettier_yaml.snap).
It checks whole-stream formatting and idempotence against Prettier's file and
snippet snapshots, excluding diagnostics without formatted output.

Append `-- --markdown` for the [Markdown report](snapshots/formatter_prettier_markdown.snap).
It includes MDX fixtures and uses the built-in formatters for MDX imports, exports,
JSX blocks and code fences. Set `PRETTIER_FILTER` to a fixture path substring
such as `mdx/` to inspect diffs without rewriting the report.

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
