# swc_formatter_yaml

Format YAML streams using the SWC Next event parser and shared layout printer.
The formatter preserves document markers, tags, anchors, aliases, comments
and block scalar content. It supports Prettier's quote, flow collection,
prose wrapping and ignore options.

Use the [YAML formatting API](../swc_formatter/README.md) for a complete file
or a UTF-8 byte range. In a custom host, pass `YamlDocumentProducer` to
`FormatSession::produce` or `FormatSession::produce_range`.
The producer rejects incomplete structures it cannot print safely. The parser
does not perform full YAML validation.

Run the [Prettier conformance suite](../../tasks/testsuite/README.md) with
`cargo run --locked -p testsuite --bin formatter -- --yaml`.
