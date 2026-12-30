# swc_next_formatter

Format a file or obtain a single edit for a selection. The
[Rust API](src/lib.rs) supports JavaScript and TypeScript, JSON and JSONC,
stylesheets, GraphQL, Markdown and MDX, markup and component templates,
TOML and YAML. The built-in host can format one language inside another.

For custom hosts, use [formatting sessions](../swc_formatter_host).
For direct document construction and printing, use the
[layout engine](../swc_formatter_core).

**Experimental.** APIs, document encoding and output can change. Use
matching wrappers and bindings. Prettier-style options can still produce
different text. See the [conformance reports](../../tasks/testsuite/README.md#formatter-conformance)
for the scope of the comparison.

## Command-line example

The `format` example infers the language from the path and prints to stdout.
Pass `--check` to report files that would change or `--write` to update
files in place. For stdin, supply `--stdin-filepath` or `--parser`.

```sh
cargo run --locked -p swc_next_formatter --example format -- --check src/*.ts
printf 'a{color:red}\n' | cargo run --locked -p swc_next_formatter --example format -- --parser css
```

The exit status is `0` on success, `1` when a check finds changes and `2` on error.

## Checking directive targets

Use `directive_targets` to check whether formatting changes the targets of
JavaScript annotations, directive prologues or TypeScript suppression comments.
Omit the candidate file to check two formatter passes.

```sh
cargo run --locked -p swc_next_formatter --example directive_targets -- before.js after.js --show-targets
```

The checker aligns syntax and tokens, so two identical calls at different
positions are distinct targets. It cannot verify types or diagnostics.

- A `/*#__PURE__*/` or `/*@__PURE__*/` annotation must still target the
  same call or constructor. In JS and JSX, a `/** @type {T} */` cast must
  still apply to the same parenthesized expression.
- For each program or function, the checker compares directives in order,
  including the raw text between quotes. Changing `"\x75se strict"` to
  `"use strict"` can activate strict mode.
- For `@ts-ignore` and `@ts-expect-error`, moving covered code off the
  diagnostic line changes the target. Moving only delimiters can leave
  the comparison inconclusive.

Exit status `0` means the checked targets were preserved. The first pass
can activate a previously inactive annotation. In two-pass mode the second
output must also match the first byte for byte. A confirmed change (`1`)
takes precedence over an inconclusive comparison (`2`). Parse errors also
return `2`.

See the [test guide](tests) for fixture and conformance checks.

## Testing

```sh
cargo test --locked -p swc_next_formatter --all-features
```
