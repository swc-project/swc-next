# swc_formatter

Source formatting, configuration, and document transport for SWC Next. Provides shared print options and JavaScript, TypeScript, JSON, JSONC, CSS, SCSS, Less, GraphQL, Markdown (including MDX), YAML, HTML, Vue, Angular, Astro, Svelte and XML formatting APIs.

**Experimental and unstable.** APIs, binary formats, and formatting output may change. Use matching SWC Next wrappers and bindings.

**File pragmas belong to the caller.** In every language, the native formatter
treats `@format`, `@prettier`, `@noformat` and `@noprettier` as ordinary comment
text. It never skips formatting based on a marker or inserts one. Check the
original file before requesting a document or range. Insert a marker only when
formatting the whole file. Local `prettier-ignore` directives still protect
their targets.

Format JavaScript and TypeScript source or an existing program AST through `js::format` and `js::format_ast`:

```rust
let output = swc_next_formatter::js::format(
    "const answer=42",
    Default::default(),
    Default::default(),
)?;
```

`js::format_range` and `js::format_ast_range` format a single selection given
as UTF-8 byte offsets. They return an optional edit containing the source range
to replace and its replacement text.

Convert `PrintConfig` into `swc_next_formatter_core::PrintOptions`, or convert `js::JsFormatterConfig` into `swc_next_formatter_js::FormatOptions`. Enable `serde` for configuration deserialization and `bridge` for internal binary document transport. See the [crate API](src/lib.rs) for options and defaults.

The JavaScript APIs use the built-in formatters for CSS, HTML, Angular
component templates, GraphQL (`gql` and `graphql`) and Markdown (`md` and
`markdown`). JavaScript formats the expressions in HTML substitutions.
GraphQL interpolations can separate complete documents. Incomplete queries
retain their template text.
To supply custom guests for CSS in JS (`css`), GraphQL, HTML,
Angular templates, or Markdown, use `js::format_with_dispatcher` or
`js::format_ast_with_dispatcher`. The dispatcher returns a template Doc with
interpolation slots. The JS formatter fills them with its `${…}` Docs before
printing. Templates without a guest use ordinary JavaScript formatting.

`json::format` accepts comments and trailing commas in both JSON and JSONC.
`SourceKind::Json` omits trailing commas in the output.
`SourceKind::Jsonc` follows the `trailing_commas` option. Use
`json::format_range` for a single selection in UTF-8 byte offsets.

```rust
use swc_next_formatter::json::{self, SourceKind};

let output = json::format(r#"{"a":[1,2]}"#, SourceKind::Json, Default::default())?;
```

Use `json::SourceKind::from_path` to select the layout by filename.
`package.json`, `package-lock.json`, `composer.json`, and `.importmap` files
use the JSON.stringify layout. Set `options.syntax.sort_package_json` to
`true` to sort top-level fields and dependencies in `package.json` only.
Sorting preserves script order and puts the `default` export condition last,
which can change the resolved entry point.

Use `css::format` for a complete stylesheet or `css::format_range` for a UTF-8
byte selection. Both format selectors, declarations and component values
while preserving opaque custom values and unknown at-rules.
The built-in host formats YAML front matter when embedded formatting is enabled.
A syntax error returns a diagnostic before the command-line example writes the file.

The example uses the same CSS formatter for `.css`, `.wxss`, `.pcss` and `.postcss`.
Use `.scss` or `.less` for preprocessor syntax. Indented Sass (`.sass`) is
unsupported. CSS-in-JS templates use the SCSS grammar for declarations and
nested rules. Escaped templates and unsupported fragments keep their raw parts.

```rust
use swc_next_formatter::css::{self, Dialect, FormatOptions};

let mut options = FormatOptions::default();
let output = css::format("a{color:red}", options)?;
assert_eq!(output, "a {\n  color: red;\n}\n");

options.syntax.dialect = Dialect::Scss;
assert_eq!(css::format("$x:1;", options)?, "$x: 1;\n");
```

Use `graphql::format` for queries, fragments and schemas. Set
`options.syntax.bracket_spacing` to `false` to omit spaces inside object
values. `graphql::format_range` expands UTF-8 byte selections to complete
top-level definitions.

```rust
let output = swc_next_formatter::graphql::format("query Q{viewer{id}}", Default::default())?;
assert_eq!(output, "query Q {\n  viewer {\n    id\n  }\n}\n");
```

Use `yaml::format` for complete YAML streams. `yaml::format_range` expands
UTF-8 byte selections to complete mapping pairs or sequence items in the
innermost block covering the selection. Indentation always uses spaces,
including when the surrounding document uses tabs. The event parser tolerates
incomplete syntax, so formatting is not a substitute for validation.

```rust
let output = swc_next_formatter::yaml::format("items:  [tea,coffee]", Default::default())?;
assert_eq!(output, "items: [tea, coffee]\n");
```

Use `markup::format` for whole HTML documents. Set `options.syntax.dialect`
for Vue, Angular, Astro, Svelte or XML. The example selects Angular for
`.component.html` and XML for standalone SVG and MathML files. SVG and
MathML inside HTML follow the HTML parser's foreign content rules.
The [markup producer](../swc_formatter_markup) preserves unsupported embedded
syntax and XML mixed content. `markup::format_range` expands a UTF-8 byte
selection to complete nodes while retaining the component's language and
whitespace rules. Use `markup::format_with_dispatcher` or
`markup::format_range_with_dispatcher` to supply custom guest formatters.

Use `markdown::format` for Markdown source and `markdown::format_ast` for a
document produced by `markdown::parse_document`. For MDX, set
`options.syntax.dialect` to `markdown::Dialect::Mdx` and use
`options.syntax.parse(source)` to build a document with the same dialect.
The `format` example selects MDX for `.mdx` files or `--parser mdx`.

The built-in formatters handle JavaScript, JSX, TypeScript, TSX, JSON, JSONC,
CSS, SCSS, Less, GraphQL, Markdown, MDX, markup and YAML code fences. YAML front matter uses the same
formatter as YAML fences. Unknown languages and incomplete code examples retain
their contents.

Use `markdown::format_with_dispatcher` or `markdown::format_ast_with_dispatcher`
to supply a host for embedded code. `BuiltinFormatters` accepts syntax options
for each built-in language. A custom `EmbeddedDispatcher` can supply others.

`markdown::format_range` and `markdown::format_ast_range` return one optional
text edit in UTF-8 byte offsets. Selections expand to complete top-level blocks
and only selected fences or front matter are dispatched.

```rust
let output = swc_next_formatter::markdown::format(
    "```ts\nconst n:number=1\n```\n",
    Default::default(),
)?;
```

## Command-line example

The `format` example infers the parser from each path and prints formatted
source to stdout in input order. Use `--check` to report files that would change
or `--write` to update them in place.

```sh
cargo run -p swc_next_formatter --example format -- index.ts README.md
cargo run -p swc_next_formatter --example format -- index.html App.vue view.component.html page.astro App.svelte feed.xml
cargo run -p swc_next_formatter --example format -- package.json settings.jsonc style.css schema.graphql config.yaml
cargo run -p swc_next_formatter --example format -- --check src/*.js
cargo run -p swc_next_formatter --example format -- --write src/*.tsx README.md
printf 'const answer:number=42\n' | cargo run -p swc_next_formatter --example format -- --stdin-filepath input.ts
printf 'a{color:red}\n' | cargo run -p swc_next_formatter --example format -- --parser css
printf '$x:1;\n' | cargo run -p swc_next_formatter --example format -- --parser scss
printf '@x:1;\n' | cargo run -p swc_next_formatter --example format -- --stdin-filepath style.less
printf '#  Title\n' | cargo run -p swc_next_formatter --example format -- --parser markdown
```

The exit status is `0` on success, `1` when `--check` finds a change, and `2`
for errors.

## Checking directive targets

Compare a file with a candidate output, or omit the candidate to check the
first and second formatter passes. Both files use the input's dialect.

```sh
cargo run -p swc_next_formatter --example directive_targets -- before.js after.js --show-targets
cargo run -p swc_next_formatter --example directive_targets -- input.ts --no-semi --width 40
```

The check aligns SWC AST nodes and source tokens. It checks a standalone
`/*#__PURE__*/` or `/*@__PURE__*/` against the call or constructor beginning
at the next token. In JS and JSX, a single-tag `/** @type {T} */` cast must
still enclose the same expression in explicit parentheses. Identical calls or
identifiers at different positions have distinct targets.
`--show-targets` prints the byte span and a source excerpt for each resolved
target in each file.

Program and function directive prologues are compared in their own scopes and
in source order. The raw values between the quotes distinguish `"use strict"`
from `"\x75se strict"`, and both activation and loss count as changes.

For `@ts-ignore` and `@ts-expect-error`, the check compares the code tokens on
the covered line, including lost or added coverage across a line break. Blank
lines and standalone line comments can intervene. This is structural coverage.
Actual diagnostics and inferred JSDoc types require a type checker.

The exit status is `0` for preserved targets, `1` for a confirmed structural
change, and `2` for a parse error or an unverified comparison. A confirmed
change takes precedence when both occur. Newly active markers are allowed on
the first pass. The second pass must also reproduce the first output bytes.
Ambiguous call chains, mixed markers, and syntax or diagnostic-line
punctuation that cannot be aligned produce an unverified result.
Moving only delimiters such as `]` or `;` across a diagnostic line returns
`2`, as does gaining code from a source line that contained only delimiters.
Moving previously covered code off the line returns `1`, even if a delimiter
stays on that line.

## Testing

Unit tests cover binary print options and document printing. The [API and fixture tests](tests) cover options, source and AST entry points, document serialization, and idempotency.

```sh
cargo test -p swc_next_formatter --all-features --locked
```
