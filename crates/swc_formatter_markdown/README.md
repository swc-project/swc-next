# swc_formatter_markdown

Markdown formatting for SWC Next. Produces a shared layout document from Markdown source or a parsed Markdown document. Supports prose wrapping, headings, lists, block quotes, reference definitions, tables, and embedded code fences.

**Experimental and unstable.** APIs and formatting output may change.

```rust
use swc_next_formatter_host::FormatSession;
use swc_next_formatter_markdown::{MarkdownDocumentProducer, SyntaxOptions};

let session = FormatSession::default();
let document = session.produce(
    &MarkdownDocumentProducer,
    "#  Example\n",
    &SyntaxOptions::default(),
)?;
let formatted = document.print(session.print_options());
```

The formatter explicitly enables the parser's `mdx` feature. Set `SyntaxOptions::dialect` to `Dialect::Mdx` for MDX source. The host can format import and export declarations and complete JSX blocks. Inline expressions, inline JSX tags and incomplete embedded code retain their source spelling.

The formatter selects extensions for each dialect based on Prettier. To adjust one feature, set the dialect first, then change a field such as `options.extensions_mut().tables`. Set `options.extensions` to `Some(Extensions::default())` for plain syntax.

Use `SyntaxOptions::parse` to build a document with the same grammar as source formatting. `parse_document` uses the formatter defaults. `parse_document_with_options` accepts explicit parser settings. A parsed document retains its grammar for both full and range formatting. Pass it to `ast_to_writer` and print with `Writer::with_doc` or call `Writer::finish` to retain a `Doc`.

`FormatSession::produce_range` and `ast_range_to_doc` accept a single UTF-8 byte range and return a replacement Doc with its actual block boundaries.

SWC intentionally preserves literal `*` and `_` where Prettier may add escapes. It changes the surrounding delimiters only when the emphasis spans and their nesting stay the same. For example, `*foo**bar*` formats as `_foo**bar_`, and `x*a**b*` keeps its original spelling.

With `ProseWrap::Always`, SWC may exceed the print width to keep a literal backslash visible or a link destination such as `#` beside its definition label. It also keeps paragraph text together where a line break would introduce a GFM table, footnote definition, math block, or Liquid block. Indented code at the start of a footnote stays on its own line. These line breaks can differ from Prettier.

Markdown prints the delimiters and indentation for code fences and front matter. The native host installs an `EmbeddedDispatcher` to select a formatter and supply the child Doc. For both kinds of block, the dispatcher receives the guest document with LF line endings, including its final line ending when present. The guest owns significant whitespace. Markdown places the closing delimiter on its own line.

Markdown prints the fence metadata and retains the source spelling of the info string when printing the decoded text would change how it parses. The deferred Prettier path exposes the decoded metadata as `FenceSlot::meta`. When embedding is disabled or the host declines a language, Markdown preserves the body and reapplies the surrounding indentation. Ignored blocks and opaque syntax retain their source content.

The native formatter and the Prettier plugin choose a fence that works for every layout of the guest Doc. The fence uses at least three markers and exceeds the longest possible run of that marker in the guest. The printer chooses line breaks and indentation for the combined document. Quoted footnotes preserve the container prefix on blank lines.

## Testing

```sh
cargo test -p swc_next_formatter_markdown --locked
```
