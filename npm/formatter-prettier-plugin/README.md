# @swc-next/formatter-prettier-plugin

JavaScript, TypeScript, JSON, JSONC, CSS, SCSS, Less, GraphQL, Markdown, MDX, YAML, HTML, Vue, Angular, Astro, Svelte, and XML formatting for Prettier, powered by SWC Next.

**Experimental and unstable.** Syntax support is incomplete, and output can differ from Prettier's built-in formatters.

## Usage

For the Prettier host, install `@swc-next/formatter-prettier-plugin` alongside Prettier and import the plugin for the language you want to format.

### File pragmas

Plugins with a built-in Prettier counterpart use its parser's `hasPragma` and
`hasIgnorePragma` hooks and its printer's `insertPragma` hook where available.
Prettier applies these options before calling the native formatter.

- `requirePragma: true` formats only files marked with `@format` or `@prettier`.
- `insertPragma: true` adds `@format` to unmarked files during whole-file formatting. Prettier ignores this option when `requirePragma` is enabled.
- `checkIgnorePragma: true` skips files marked with `@noformat` or `@noprettier`.

JSON always satisfies `requirePragma` and ignores the other two options.
JSONC uses JavaScript docblocks. JSON.stringify checks for markers but has no
insertion hook, so `insertPragma` never adds a comment to a package manifest.

Markdown and MDX recognize HTML and JSX comment markers. Insertion adds
`<!-- @format -->` after any front matter. CSS, SCSS and Less use Prettier's
stylesheet docblock rules after front matter. SWC skips insertion before a
leading `@charset` to keep the encoding declaration first.

### Front matter

CSS, SCSS, Less, HTML, Markdown and MDX recognize YAML (`---`) and TOML
(`+++`) front matter at the start of a document. Prettier uses `swc-yaml`
when registered and its YAML parser otherwise. Load a TOML plugin to format
TOML headers. SWC keeps the original header and formats the rest of the file
if embedding is disabled, a parser is unavailable, or formatting fails.
It also preserves the header if the formatted content could contain its
closing marker, even inside a string. A YAML header opened with `---`
accepts both `---` and `...` as closing markers.

### JavaScript and TypeScript

```js
import * as prettier from "prettier";
import * as swc from "@swc-next/formatter-prettier-plugin/javascript";

const code = await prettier.format("const answer:number=42", {
  plugins: [swc],
  parser: "swc-ts",
});
```

Use `swc` for JavaScript and JSX, `swc-ts` for TypeScript, and `swc-tsx` for TSX. Set `filepath` instead of `parser` to infer the language, including declaration files and CommonJS extensions.

With `prettier-ignore`, `semi` applies only to terminators controlled by the
surrounding statement list or class. See [ignored statements and fields](../../crates/swc_formatter_js/README.md#ignored-statements-and-fields).

Prettier checks the leading block comment after an optional shebang. With
`checkIgnorePragma`, an ignore tag takes precedence over a formatting tag in
the same comment. Skipped files keep their original text and cursor position.

Prettier selects a guest for each embedded language. Load the CSS plugin to
use `swc-scss` for CSS templates. Without it the JavaScript plugin requests
`scss`. SWC formats the surrounding JavaScript or TypeScript and each
`${…}` interpolation.

| Language | Recognized templates |
| --- | --- |
| CSS (SCSS parser) | `css`, `css.global`, `css.resolve`, styled-components tags such as `styled.button`, JSX `css` props, `<style jsx>`, and Angular component `styles` |
| GraphQL | `gql`, `graphql`, `graphql.experimental`, template arguments to `graphql()`, and `/* GraphQL */` |
| HTML | `html` and `/* HTML */` |
| Angular | The `template` property in `@Component({...})` |
| Markdown | `md` and `markdown` templates without interpolations |

Set `embeddedLanguageFormatting: "off"` to preserve template text. If a guest parser fails or its document loses or reorders an interpolation, SWC uses the ordinary JS template layout.

Range formatting through Prettier requires a host with the proposed [`printer.getRangeNodes` hook](https://github.com/prettier/prettier/pull/20264). Prettier 3.10.2 returns the original source unchanged for a range request.

On a host with the hook, pass `rangeStart` and `rangeEnd` as UTF-16 offsets in the original string, with an exclusive end. SWC expands the selection to complete statements and uses the surrounding program to place semicolons. Selecting a block delimiter or only whitespace between statements normally selects the whole block. For a class static block, selecting a delimiter selects the enclosing statement, while selecting whitespace between statements selects the braced body. Partial range edits preserve trailing whitespace at the end of the file. Prettier handles cursor relocation, the BOM, and the configured line endings.

```js
const code = await prettier.format("const first=1;\nconst second=2;", {
  plugins: [swc],
  parser: "swc",
  rangeEnd: 14,
});
// "const first = 1;\nconst second=2;"
```

### Native range formatting

For the native or Wasm host, import `formatRange` from `@swc-next/formatter-prettier-plugin/javascript/native`. This entry runs independently of Prettier. It takes the complete source, a single `{ start, end }` selection in UTF-16 code units, and optional SWC parser and formatter settings such as `lang: "ts"` or `semicolons: "as-needed"`. Pass its result to `printRange` in `@swc-next/formatter`. See the [native host example](../formatter/README.md#range-formatting).

### JSON and JSONC

```js
import * as prettier from "prettier";
import * as json from "@swc-next/formatter-prettier-plugin/json";

const text = await prettier.format('{"items":[1,2,]}', {
  plugins: [json],
  filepath: "settings.jsonc",
});
```

The plugin infers `swc-json` from `.json` and `swc-jsonc` from `.jsonc`.
Both accept comments and trailing commas and support `bracketSpacing` and
`objectWrap`. JSON omits trailing commas in the output. JSONC follows `trailingComma`.

The plugin selects `swc-json-stringify` for `package.json`, `package-lock.json`,
`composer.json`, and `.importmap` files. It accepts strict JSON and expands
nonempty objects and arrays. Set `sortPackageJson: true` to sort top-level
fields and dependencies in `package.json` only. Sorting preserves script
order and puts the `default` export condition last, which can change the
resolved entry point. Sorting defaults to off.

On a Prettier host with `printer.getRangeNodes`, `rangeStart` and `rangeEnd`
select the smallest complete value covering the range. JSON.stringify
expands nonempty selections to the whole file. For native or Wasm,
import `formatRange` from `@swc-next/formatter-prettier-plugin/json/native`
and pass its result to `printRange` from `@swc-next/formatter`. Provide
`filepath` for inference or set `lang` explicitly.

### CSS, SCSS and Less

Load `@swc-next/formatter-prettier-plugin/css` for stylesheets and Markdown
fences. `swc-css` infers the dialect from `filepath` and defaults to CSS.
It accepts `.css`, `.wxss`, `.pcss`, `.postcss`, `.scss` and `.less`.
Use `swc-scss` or `swc-less` to force a dialect for snippets without a
filename. Indented Sass is unsupported.

In Less, SWC preserves the spelling of CSS keywords in variables and mixin
arguments. For `@name: INITIAL; .theme-@{name} { color: red; }`, Prettier
3.10.2 changes the compiled selector from `.theme-INITIAL` to `.theme-initial`.

Less inserts the contents of a variable or property into a quoted string
without escaping the enclosing quote. For `@size: '12"';`, Prettier 3.10.2
changes `content: '@{size}'` to `content: "@{size}"`, which compiles to
invalid CSS. SWC keeps the delimiters around `@{…}` and `${…}` and preserves
escapes and nested quotes that interpolation can expose. Standalone literals
and `~`-escaped strings follow `singleQuote` when their contents stay intact.

SWC preserves the spelling of CSS Modules scope operators. Prettier 3.10.2
changes `:GLOBAL(.Card:hover)` to `:global(.Card:hover)`. With
`postcss-modules-local-by-default`, that change makes `Card` global and
removes its local export.

SWC preserves [case-sensitive feature value names](https://www.w3.org/TR/css-fonts-4/#font-feature-values)
inside `@font-feature-values`. For `@styleset { Fancy: 1; fancy: 2; }`,
Prettier 3.10.2 lowercases both names to `fancy`, leaving `styleset(Fancy)`
without a matching definition.

SWC formats `selector()` arguments as selectors inside `@supports` and
`@import … supports()`, including nested conditions. Prettier 3.10.2 prints
`SeLeCtOr(.card:hover)` as `SeLeCtOr(.card: hover)` in these conditions.
The space makes the selector invalid and the condition false.

In custom property tests, SWC preserves values such as the comma in
`@supports (--list: ,)`. Prettier 3.10.2 drops the comma. Even a single
space can be significant here because Dart Sass rejects an empty value.

In CSS templates, the [plugin report](test/prettier-plugin-conformance.json)
tracks differences from Prettier 3.10.2 when the SWC CSS plugin is loaded.

- SWC keeps [selector queries](../../crates/swc_formatter/tests/fixtures/js/templates/css/supports.js)
  valid inside `@supports` conditions.
- SWC preserves [CSS Modules scope](../../crates/swc_formatter/tests/fixtures/js/templates/css/scope.js)
  just as it does in standalone stylesheets.
- SWC keeps an [interpolated function name](../../crates/swc_formatter/tests/fixtures/js/templates/css/function.js)
  next to `(`. A line break there turns `translateX(30px)` into an invalid transform.
- SWC keeps the original quotes around [interpolated strings](../../crates/swc_formatter/tests/fixtures/js/templates/css/string.js).
  Changing `content: '${text}'` to `content: "${text}"` breaks the declaration
  when `text` is `12"`. Static strings still follow `singleQuote`.

```js
import * as css from "@swc-next/formatter-prettier-plugin/css";

await prettier.format(source, {
  plugins: [css],
  filepath: "styles.scss",
});
```

On hosts with `printer.getRangeNodes`, a selection expands to complete
rules or declarations in their enclosing block. For Native or Wasm, call
`formatRange` from `@swc-next/formatter-prettier-plugin/css/native` with
UTF-16 offsets, then `printRange` from `@swc-next/formatter`. Use `filepath`
for inference or set `dialect` explicitly.

### HTML, Vue, Angular, Astro, Svelte and XML

Load `@swc-next/formatter-prettier-plugin/markup` for `swc-html`, `swc-vue`,
`swc-angular`, `swc-astro`, `swc-svelte` and `swc-xml`. File inference treats
`.component.html` as Angular and standalone SVG and MathML files as XML.

```js
import * as prettier from "prettier";
import * as markup from "@swc-next/formatter-prettier-plugin/markup";

const output = await prettier.format("<template><p>{{x+y}}</p></template>", {
  plugins: [markup],
  filepath: "App.vue",
});
```

Scripts, styles and template expressions use the built-in SWC formatters.
With the SWC JavaScript plugin, registered `swc-html` and `swc-angular`
parsers take precedence in templates. The SWC Markdown plugin also uses
registered markup parsers in code fences.

HTML, Vue and Angular use Prettier's HTML pragma hooks. Svelte recognizes
a leading `<!-- @format -->` or `<!-- @prettier -->` for `requirePragma`.
Astro and XML do not apply file pragmas.

On a Prettier host with `printer.getRangeNodes`, selections expand to complete
nodes. Prettier 3.10.2 leaves plugin selections unchanged. For native or Wasm
formatting, import `formatRange` from
`@swc-next/formatter-prettier-plugin/markup/native` and pass its result to
`printRange` from `@swc-next/formatter`. Use UTF-16 offsets and specify
`filepath` or `dialect` for inputs other than HTML.

### GraphQL

Use `swc-graphql` for operations, fragments and schemas, or set `filepath` to a
`.graphql`, `.gql` or `.graphqls` path. The plugin honors `bracketSpacing` for
object values and supports GraphQL pragmas and `# prettier-ignore`.

```js
import * as prettier from "prettier";
import * as graphql from "@swc-next/formatter-prettier-plugin/graphql";

const query = await prettier.format("query Q{viewer{id}}", {
  plugins: [graphql],
  parser: "swc-graphql",
});
```

Load this plugin alongside the JavaScript or Markdown plugin to format
GraphQL templates or fenced code blocks with SWC.

On a Prettier host with `printer.getRangeNodes`, selections expand to complete
top-level definitions. For native or Wasm formatting, pass the result of
`formatRange` from `@swc-next/formatter-prettier-plugin/graphql/native` to
`printRange` from `@swc-next/formatter`. Both use UTF-16 offsets.

### YAML

Use `swc-yaml` for a complete YAML stream or infer the parser from a `.yaml`
or `.yml` filename. The formatter uses spaces for indentation even when
`useTabs` is enabled. It preserves tabs in scalar content.

```js
import * as prettier from "prettier";
import * as yaml from "@swc-next/formatter-prettier-plugin/yaml";

const text = await prettier.format("items:  [tea,coffee]", {
  plugins: [yaml],
  parser: "swc-yaml",
});
```

Load both the Markdown and YAML plugins to use SWC for YAML fences and front matter.

For `.prettierrc`, `.stylelintrc` and `.lintstagedrc`, the plugin tries JSON
first for both whole files and selections. Set `embeddedLanguageFormatting`
to `"off"` to use YAML directly.

On a Prettier host with `printer.getRangeNodes`, selections expand to complete
mapping pairs or sequence items. Flow collections and multiline scalars stay
with their entry. For native or Wasm formatting, pass the result of
`formatRange` from `@swc-next/formatter-prettier-plugin/yaml/native` to
`printRange` from `@swc-next/formatter`. Both use UTF-16 offsets. Pass the
same `indentWidth` to both calls when customizing indentation.

### Markdown

Load the Markdown entry for the `swc-markdown` and `swc-mdx` parsers. Prettier selects `swc-mdx` for `.mdx` files. MDX uses embedded formatting for module declarations and JSX blocks and preserves inline expressions.

```js
import * as prettier from "prettier";
import * as markdown from "@swc-next/formatter-prettier-plugin/markdown";

const text = await prettier.format("# Hello\n\nSome Markdown.", {
  plugins: [markdown],
  filepath: "README.md",
});
```

Markdown uses the available Prettier plugins for fenced code blocks and YAML or TOML front matter. It preserves source when embedding is disabled, the language is unknown, or the guest formatter fails. Ignore directives preserve the affected Markdown.

Load the SWC JavaScript plugin alongside the Markdown plugin to omit semicolons around standalone JSX in code fences. Prettier's built-in JavaScript printer may add a semicolon when the parent parser is `swc-markdown` or `swc-mdx`.

On a Prettier host with `printer.getRangeNodes`, use `rangeStart` and `rangeEnd` to format the top-level blocks intersecting a selection. Tables, lists, quotes, front matter and fenced code blocks are selected as units. Adjacent lists of the same kind share a range so their markers keep the lists separate.

For native or Wasm formatting, import `formatRange` from `@swc-next/formatter-prettier-plugin/markdown/native` and pass its result to `printRange` from `@swc-next/formatter`. Both use UTF-16 offsets. Selected code fences use the native embedded formatters by default. Pass `{ includeEmbeds: false }` to preserve their contents.

## Limitations

Formatting runs through native or WebAssembly bindings and requires a Node.js version that supports loading synchronous ES modules with `require()`. Browser standalone is not packaged.

The outer document's printer controls range formatting. A plugin loaded for a fenced code block receives the whole block when the Markdown printer chooses to format it. Loading a code plugin alone does not add range support to Prettier's built-in Markdown printer.

Prettier's `--debug-check` checks formatting idempotence and skips AST equivalence while the plugins expose source wrappers.

## Testing

Build the native or Wasm bindings for both `@swc-next/formatter` and `@swc-next/formatter-prettier-plugin`. Then run `test` or `test:wasm` with the `@swc-next/formatter-prettier-plugin` filter.

To run the range integration tests against a preview build, set `SWC_PRETTIER_RANGE_HOST` to the absolute path to its standalone ESM entry. The range binding and plugin hook tests also run with the workspace version of Prettier.

Both commands generate the [conformance report](test/prettier-plugin-conformance.json) for local JS, TS, JSON, and JSONC fixtures. It compares the SWC and Prettier printers, then the SWC plugin and Prettier's built-in formatters. The [formatter conformance suite](../../tasks/testsuite#formatter-conformance) tracks pass rates against upstream Prettier snapshots.
