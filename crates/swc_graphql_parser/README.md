# swc_next_graphql_parser

Inspect GraphQL queries, fragments and schema definitions without building a
tree. The [parser API](src/lib.rs) exposes the grammatical role of each token
so a caller can distinguish an alias from the name it refers to.

Use a schema-aware validator to check operations against a schema.

## Testing

```sh
cargo test --locked -p swc_next_graphql_parser
```
