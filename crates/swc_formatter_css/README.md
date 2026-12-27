# swc_formatter_css

Format CSS, SCSS and Less using the [CSS event parser](../swc_css_parser)
and the shared layout printer. Use the [standalone formatting
API](../swc_formatter/README.md) or pass `CssDocumentProducer` to
`FormatSession::produce` in a custom host. For partial edits, use
`css::format_range` or `FormatSession::produce_range`. Ranges expand to
complete rules or declarations and leave unselected text intact.

`FormatOptions::syntax` defaults to CSS. Set `options.syntax.dialect` to
`Dialect::Scss` or `Dialect::Less` to format preprocessor source. Both
`Dialect::Css` and `Dialect::PostCss` accept PostCSS extensions in the
formatter. Indented Sass is unsupported.

The formatter normalizes CSS strings, numbers and selectors. It preserves
opaque custom values, unknown at-rules and items marked with `/* prettier-ignore */`.
SCSS and Less also recognize `// prettier-ignore`.
YAML (`---`) and TOML (`+++`) front matter stay verbatim unless a host
handles the language.
Use `swc_next_formatter::css::format` for built-in YAML support.
Literal lines follow the configured line ending. Syntax errors return the
first diagnostic with its UTF-8 byte span. A successful result does not imply
that every selector or declaration is valid in a browser.

Run `cargo test --locked -p swc_next_formatter --test api css` for the public
API tests or see the [CSS benchmarks](../../tasks/benchmark/css.md).
