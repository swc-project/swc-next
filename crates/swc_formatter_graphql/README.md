# swc_formatter_graphql

Format GraphQL operations, fragments and schema definitions with the
[GraphQL event parser](../swc_graphql_parser) and shared layout printer.
The formatter supports comments, block strings, `# prettier-ignore` and
spacing inside object values. It accepts experimental fragment arguments
and returns the first syntax error with its UTF-8 byte span.

Use the [GraphQL formatting API](../swc_formatter/README.md) for a file or
selection. In a custom host, pass `GraphqlDocumentProducer` to
`FormatSession::produce` or `FormatSession::produce_range`.

Run the [Prettier conformance suite](../../tasks/testsuite/README.md) with
`cargo run --locked -p testsuite --bin formatter -- --graphql`.
