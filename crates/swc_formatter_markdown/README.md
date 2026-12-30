# swc_next_formatter_markdown

Build layouts for Markdown and MDX, including lists, tables, references,
JSX and embedded code. The [producer API](src/lib.rs) accepts source or a
parsed document. Its default extensions differ from the
[standalone parser](../swc_markdown_parser).

Use the [source formatter](../swc_formatter) to print a file or format a
selection with the built-in embedded languages.

## Testing

```sh
cargo test --locked -p swc_next_formatter_markdown
```
