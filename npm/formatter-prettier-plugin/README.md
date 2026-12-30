# @swc-next/formatter-prettier-plugin

Format source with SWC inside Prettier. Install this package alongside
Prettier and import the languages you need. The plugins use native or
WebAssembly bindings in Node.js. They require synchronous ES module
loading from `require()`. Browser standalone is unsupported.

**Experimental.** Syntax support is incomplete and output can differ
from Prettier's built-in formatters. For example, SWC preserves case in
Less variables used in selectors and significant spaces in SVG labels.

## Usage

```js
import * as prettier from "prettier";
import * as javascript from "@swc-next/formatter-prettier-plugin/javascript";

const text = await prettier.format("const answer:number=42", {
  plugins: [javascript],
  parser: "swc-ts",
});
// "const answer: number = 42;\n"
```

Use `filepath` for file detection or `parser` for a snippet. Each entry
below is a subpath of `@swc-next/formatter-prettier-plugin`.

| Entry | Parsers | Selection expands to |
| --- | --- | --- |
| `javascript` | `swc`, `swc-ts`, `swc-tsx` | Statements and their attached comments |
| `json` | `swc-json`, `swc-jsonc`, `swc-json-stringify` | A complete value or the whole file for stringify |
| `css` | `swc-css`, `swc-scss`, `swc-less` | Rules or declarations |
| `graphql` | `swc-graphql` | Top-level definitions |
| `markdown` | `swc-markdown`, `swc-mdx` | Top-level blocks, including complete lists and fences |
| `markup` | `swc-html`, `swc-vue`, `swc-angular`, `swc-astro`, `swc-svelte`, `swc-xml` | Complete markup nodes |
| `toml` | `swc-toml` | Top-level entries with trailing comments |
| `yaml` | `swc-yaml` | Mapping pairs or sequence items |

## Range formatting

Prettier needs the outer printer's `getRangeNodes` hook to format a
selection. A host without this hook can return the original source.
Pass `rangeStart` and `rangeEnd` as UTF-16 offsets, with an exclusive end.
A code plugin alone cannot select a fence inside a Markdown document.

For native or Wasm printing without Prettier, import `formatRange` from
the language entry with `/native` appended. Pass its result to
[`printRange`](../formatter/README.md#range-formatting). The returned edit
can extend beyond the requested selection. Native Markdown selections
use SWC's built-in formatters for supported fences. Pass
`{ includeEmbeds: false }` to `formatRange` to preserve their contents.

## File pragmas

Prettier handles `requirePragma`, `insertPragma` and `checkIgnorePragma`
through the language hooks. These operate on the file. A local
`prettier-ignore` protects the syntax it precedes.

- JSON always satisfies `requirePragma`. JSONC uses JavaScript docblocks.
  The stringify parser never inserts a pragma into a manifest.
- TOML and YAML use leading `#` comments for file pragmas.
- Stylesheets keep a leading `@charset` first. Markdown and MDX place an
  inserted pragma after front matter.
- HTML, Vue and Angular use the HTML hooks. Svelte checks a leading HTML
  comment for `requirePragma`. Astro and XML have no file pragma hooks.

## Embedded languages

The outer language determines which formatter handles embedded code.
Set `embeddedLanguageFormatting` to `"off"` to keep embedded source.

### JavaScript and TypeScript templates

Register the corresponding SWC plugin alongside `javascript` to select
the first parser in each row. Otherwise Prettier uses the fallback.

| Language | Recognized templates | SWC parser | Fallback |
| --- | --- | --- | --- |
| CSS | `css`, `css.global`, `css.resolve`, `styled.button`, JSX `css` props, `<style jsx>` and Angular component `styles` | `swc-scss` | `scss` |
| GraphQL | `gql`, `graphql`, `graphql.experimental`, template arguments to `graphql()` and `/* GraphQL */` | `swc-graphql` | `graphql` |
| HTML | `html` and `/* HTML */` | `swc-html` | `html` |
| Angular | The `template` property in `@Component({...})` | `swc-angular` | `angular` |

The `md` and `markdown` tags accept templates without interpolations.
They always request `markdown`, even when `swc-markdown` is registered.
JavaScript formats each `${…}` expression. If the embedded parser fails
or its document loses or reorders an interpolation, the plugin uses
the ordinary JavaScript template layout.

### Markdown and MDX

Fences use the registered parsers for the requested language. Load
`javascript` alongside `markdown` to keep standalone JSX in a fence
free of trailing semicolons. Prettier's built-in JavaScript printer
can turn `<Foo />` into `<Foo />;` in this context. Unknown languages
and failed embeds retain the original fence body.

MDX uses Prettier's JavaScript parsers for module declarations and
JSX blocks and preserves inline expressions.

### Component files

Scripts, styles and template expressions use SWC's built-in formatters.
Registering a separate plugin for these languages is unnecessary.
A `.component.html` path selects Angular. Standalone SVG and MathML
files use XML.

### Front matter

Stylesheets, HTML, Markdown and MDX recognize YAML (`---`) and TOML (`+++`)
headers. YAML also accepts `...` as a closing marker. Register the `yaml`
or `toml` entry alongside the host to use `swc-yaml` or `swc-toml` for
headers and Markdown fences. The parent keeps the original header when no guest is
available, formatting fails or the result could introduce a closing
marker, even inside a string.

## Language-specific options

- `swc-json` and `swc-jsonc` accept comments and trailing commas. Only
  JSONC can print trailing commas. `package.json`, `package-lock.json`,
  `composer.json` and `.importmap` files select `swc-json-stringify`,
  which requires strict JSON. `sortPackageJson` applies only to
  `package.json` and is opt-in because moving the `default` export
  condition can change module resolution.
- `swc-css` can infer SCSS or Less from the filename. Indented Sass is
  unsupported. Interpolated strings can keep their original quotes even
  with `singleQuote` enabled.
- `swc-toml` keeps keys and tables in source order. It uses `singleQuote`
  for quoted keys and strings where changing delimiters requires no escapes,
  and `bracketSpacing` for inline tables. It keeps single-line inline tables
  compatible with TOML 1.0 and accepts TOML 1.1 syntax.
- YAML uses spaces for indentation even with `useTabs` enabled. For
  `.prettierrc`, `.stylelintrc` and `.lintstagedrc` the plugin tries JSON
  first when embedding is enabled.

## Testing

Build the bindings for both packages. From the workspace root, run
`pnpm --filter @swc-next/formatter-prettier-plugin test` or use `test:wasm`.
To test a host with range support, set `SWC_PRETTIER_RANGE_HOST` to its
absolute standalone ESM entry path.

The [local report](test/prettier-plugin-conformance.json) compares both
printers and the built-in Prettier formatters. The [conformance suite](../../tasks/testsuite/README.md#formatter-conformance)
checks upstream snapshots. Prettier's `--debug-check` skips AST equivalence
for these source wrappers, so a stable second pass alone cannot establish
semantic equivalence.
