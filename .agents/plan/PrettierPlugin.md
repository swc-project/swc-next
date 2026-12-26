# Prettier plugin

`@swc-next/formatter-prettier-plugin` runs SWC's [language formatters] through
the [Prettier plugin API]. Rust builds a Doc. The plugin converts it to a
Prettier Doc, and Prettier prints it. The syntax tree stays in Rust.

The plugin is experimental. It runs in Node.js with native or WebAssembly
bindings. Browser standalone support is not packaged.

## Language entries

Load the subpath for each language you want SWC to format. Set `parser`
explicitly or let Prettier infer it from `filepath`. SWC parser names leave
Prettier's built-in parsers available.

```js
import * as prettier from "prettier";
import * as swc from "@swc-next/formatter-prettier-plugin/javascript";

const source = "const answer:number=42";
const code = await prettier.format(source, {
  plugins: [swc],
  parser: "swc-ts",
  printWidth: 100,
});
```

| Subpath       | Parsers                                                                    |
| ------------- | -------------------------------------------------------------------------- |
| `/javascript` | `swc`, `swc-ts`, `swc-tsx`                                                 |
| `/json`       | `swc-json`, `swc-jsonc`, `swc-json-stringify`                              |
| `/css`        | `swc-css`, `swc-scss`, `swc-less`                                          |
| `/graphql`    | `swc-graphql`                                                              |
| `/markdown`   | `swc-markdown`, `swc-mdx`                                                  |
| `/markup`     | `swc-html`, `swc-vue`, `swc-angular`, `swc-astro`, `swc-svelte`, `swc-xml` |
| `/yaml`       | `swc-yaml`                                                                 |

The [JavaScript entry] selects `swc` for JS and JSX, `swc-ts` for TS, and
`swc-tsx` for TSX. The path also selects module mode for `.mjs` and `.mts`,
CommonJS mode for `.cjs` and `.cts`, and unambiguous parsing otherwise.
`.d.ts`, `.d.mts`, and `.d.cts` enable declaration parsing with `swc-ts`.
See the [plugin README] for other file associations and usage examples.

## Formatting pipeline

```text
Source → Prettier parser wrapper → Rust parser and Doc producer
       → SWCD buffer → JavaScript decoder → Prettier Doc → text
```

1. Prettier selects a parser, resolves options, and applies file pragmas.
2. The parser wraps the source and language information. Its `astFormat`
   selects a printer. For example, the JS parser returns
   `{ type: "SWCFMT", source, lang }`.
3. The printer invokes the language binding and decodes the Doc. Rust
   handles syntax, comments, local ignore directives, and parentheses.
   Some printers defer embedded regions to Prettier's `embed` hook.
4. The printer returns the assembled Doc. Prettier handles final layout,
   line endings, the BOM, and cursor relocation.

The wrapper exposes UTF-16 source positions. Visitors can see deferred
templates in JS, but cannot traverse an ESTree program. Prettier's
`--debug-check` checks idempotence and skips AST equivalence for these
wrappers. Cursor tracking uses Prettier's whole-document fallback.

The name `@swc-next/prettier-plugin-swc-parser` is reserved for a possible
separate plugin that would supply an AST to Prettier's own printer.

### File pragmas

Prettier owns file selection, option precedence, and whole-file insertion.
Where available, the plugins reuse the built-in parser's `hasPragma` and
`hasIgnorePragma` hooks and the printer's `insertPragma` hook. This keeps
[file policy] outside native formatters.

For example, JSON.stringify has a separate printer key with no insertion
hook. CSS skips insertion before a leading `@charset`, including after
front matter. See [pragma support] for the rules by language.

### Options

Each entry maps normalized Prettier options to the corresponding SWC
settings. The [JS adapter] uses Prettier's JavaScript option declarations
and forwards options including `objectWrap: "collapse"`,
`experimentalTernaries: true`, `experimentalOperatorPosition: "start"`,
`quoteProps: "consistent"`, and `singleAttributePerLine`. The bridge
accepts `printWidth` from 0 to 65535 and `tabWidth` from 0 to 64.

The host passes resolved print settings through the bridge, including
`endOfLine` for [JSX attributes]. Syntax rules follow the shared
[width constraint]. Only the printer decides what fits.

### Embedded languages

- **[JavaScript templates].** The JS printer exposes deferred templates
  to `embed`. It prefers registered SWC parsers for SCSS, GraphQL, HTML,
  and Angular and otherwise requests the corresponding Prettier parsers.
  Markdown templates use `markdown`. JS fills the interpolation slots.
  JS uses its ordinary template layout if the guest fails or if the
  result drops, duplicates, or reorders a slot.
- **[Markdown].** The printer uses `textToDoc` for fenced code and front
  matter. If a guest is unavailable or fails, the original body remains.
- **[Markup].** Scripts, styles, and template expressions use SWC's
  built-in formatters within the Rust session.
- **[YAML].** For configuration files such as `.prettierrc`, the plugin
  tries JSON first. For a selection it uses the JSON range producer so
  the edit stays within the selected syntax.

Setting `embeddedLanguageFormatting: "off"` disables guest formatting.

### Ranges

Plugin range formatting requires [`printer.getRangeNodes`][range hook].
The pinned version of Prettier leaves plugin selections unchanged.

On a compatible host, the [range adapter] keeps the complete source and
the requested half-open UTF-16 range. Rust expands the selection to
complete syntax. The binding returns the actual replacement bounds in
UTF-16 units alongside the Doc. The adapter preserves the surrounding
text and supplies the original line context for layout.

The [native range API] works independently of Prettier. Call `formatRange`
from the language's `/native` entry and pass the result to `printRange`
from `@swc-next/formatter` with the same source and layout settings.

## Binary transport

The [Rust encoder] and [protocol reader] share a private wire format. Use
matching JavaScript, native, and Wasm versions. Rust returns owned bytes.
Source references, arena lifetimes, and native pointers stay in Rust.

### Documents and errors

A successful response uses the following frame. Integers are little endian.

```text
"SWCD"
version: u32 = 0
fragmentCount: u32
stringBytes: u32
fragments: [instructionBytes: u32, instructions] × fragmentCount
UTF-8 string pool
optional metadata: [byteLength: u32, recordCount: u32, records]
```

Fragment zero is the root. Each instruction has a one-byte opcode followed
by its operands. Text uses an offset and length in the string pool. Shared
fragments use numeric IDs. Each closing instruction identifies its scope.
Normal, absolute, and conditional indents share a closing instruction.

The optional section contains length-prefixed records for data such as
range bounds and embedded templates. The frame reader checks the lengths.
Each language adapter interprets its own records.

A syntax error uses `SWCE`, the document version, two UTF-8 byte offsets
(start and end), and a UTF-8 message. The [result adapter] reports a
`SyntaxError` with UTF-16 offsets and adds line and column information in
`loc` for Prettier. Invalid arguments use ordinary binding exceptions.

### Configuration records

The [options protocol] has its own version. The JS formatter encoder
writes a 25-byte version 1 record with a presence mask, a 16-bit line
width, and one-byte fields for the remaining settings.
The resolved line ending uses 0 for LF, 1 for CRLF, and 2 for CR. Parser
options use the separate [parser protocol].

## Document conversion

The [protocol reader] validates the frame version and lengths. The
[decoder] checks opcodes, scope pairs, bounds, and fragment references.
Both sides use explicit work lists to traverse the directed acyclic graph
of fragments. The encoder deduplicates strings by content and reuses
references to the same fragment projection.
The decoder rejects cycles and builds each fragment once in dependency order.

| Rust document                        | Prettier document                                                |
| ------------------------------------ | ---------------------------------------------------------------- |
| Text                                 | String                                                           |
| Line / soft line                     | `line` / `softline`                                              |
| Hard / literal line                  | `hardline` / `literalline`                                       |
| Literal line with active indentation | `markAsRoot(literalline)`                                        |
| Break parent                         | `breakParent`                                                    |
| Group                                | `group` with its break request, optional ID, and expanded states |
| Indent, absolute indent, align       | `indent`, root-relative alignment, `align`                       |
| Conditional content / indent         | `ifBreak` / `indentIfBreak`                                      |
| Alternatives                         | `conditionalGroup`                                               |
| Fill entries and separators          | Alternating `fill` parts                                         |
| Line suffix scope / boundary         | `lineSuffix` / `lineSuffixBoundary`                              |
| Shared / flat fragment               | Cached Doc for the original or projected fragment                |
| Label                                | `label` with the associated content                              |

### Whitespace

Text preserves complete strings, including embedded CR and LF. Explicit
literal lines follow the resolved output line ending. Spaces are text.
Consecutive spaces and flat `line` nodes remain distinct. Ordinary broken
lines trim trailing horizontal whitespace. Literal lines preserve it.

A line suffix carries its complete Doc, including any separating space
and parent break. Prettier controls when it flushes.

### Groups and conditions

A condition reads the current execution mode or a named group. The
decoder maps each named ID to one Symbol per document, even when a
reference precedes its group. Both branches of `ifBreak` remain visible
to Prettier's break propagation.

A fragment that defines a named group cannot be forced flat. For a flat
projection, Rust removes eligible anonymous layout scopes and resolves
current-mode conditions before transport. Named conditions retain their
group references. For a named conditional indent, only the body is
projected. The decoder preserves the condition and leaves all fit
decisions to Prettier.

## Verification

```sh
pnpm install
pnpm --filter @swc-next/formatter --filter @swc-next/formatter-prettier-plugin build
pnpm --filter @swc-next/formatter-prettier-plugin test
pnpm --filter @swc-next/formatter --filter @swc-next/formatter-prettier-plugin build:wasm
pnpm --filter @swc-next/formatter-prettier-plugin test:wasm
```

The [plugin tests] run against both bindings. They cover options, locations,
malformed buffers, whitespace, embeddings, and ranges. Set
`SWC_PRETTIER_RANGE_HOST` to a compatible standalone ESM entry to run
host-level range tests.

The [plugin report] uses local JS, TS, JSON, and JSONC fixtures and their
nearest `options.json`. It compares the Rust and Prettier printers on SWC
Docs, then compares the plugin with Prettier's built-in formatters.
[`@swc-next/formatter`][native printer] encodes Docs and prints SWCD buffers
with the Rust printer. The [native conformance suite] tracks upstream
snapshots separately.

Use the same normalized source and options for printer comparisons.
Include encoding, decoding, allocation, and layout in end-to-end
performance measurements.

[language formatters]: Formatter.md
[Prettier plugin API]: https://prettier.io/docs/plugins
[JavaScript entry]: ../../npm/formatter-prettier-plugin/src-js/javascript/index.js
[plugin README]: ../../npm/formatter-prettier-plugin/README.md
[file policy]: FormatterInvariants.md#file-pragmas
[pragma support]: ../../npm/formatter-prettier-plugin/README.md#file-pragmas
[JS adapter]: ../../npm/formatter-prettier-plugin/src-js/javascript/options.js
[JSX attributes]: FormatterJavaScript.md#grammar-contexts
[width constraint]: FormatterInvariants.md#document-construction
[JavaScript templates]: ../../npm/formatter-prettier-plugin/src-js/javascript/embed.js
[Markdown]: ../../npm/formatter-prettier-plugin/src-js/markdown/fences.js
[Markup]: ../../npm/formatter-prettier-plugin/src-js/markup/index.js
[YAML]: ../../npm/formatter-prettier-plugin/src-js/yaml/index.js
[range hook]: https://github.com/prettier/prettier/pull/20264
[range adapter]: ../../npm/formatter-prettier-plugin/src-js/range.js
[native range API]: ../../npm/formatter/README.md#range-formatting
[Rust encoder]: ../../crates/swc_formatter_core/src/document/encode.rs
[protocol reader]: ../../packages/protocol/document.js
[result adapter]: ../../npm/formatter-prettier-plugin/src-js/result.js
[options protocol]: ../../packages/protocol/formatter.js
[parser protocol]: ../../packages/protocol/parser.js
[decoder]: ../../npm/formatter-prettier-plugin/src-js/decode.js
[plugin tests]: ../../npm/formatter-prettier-plugin/test
[plugin report]: ../../npm/formatter-prettier-plugin/test/prettier-plugin-conformance.json
[native printer]: ../../npm/formatter/README.md
[native conformance suite]: ../../tasks/testsuite/README.md#formatter-conformance
