# swc_next_markdown_parser

Read Markdown and MDX for highlighting, formatting or source edits.
The [parser API](src/lib.rs) exposes syntax events, resolved references and
the original source ranges of nested content.

Choose the input grammar separately from the events your consumer needs.
See the [formatter](../swc_formatter_markdown) for layout and embedded code.
CommonMark and GitHub Flavored Markdown support is partial, even with
`Extensions::GFM` enabled.

## Testing

```sh
cargo test --locked -p swc_next_markdown_parser
cargo test --locked -p swc_next_markdown_parser --no-default-features
```
