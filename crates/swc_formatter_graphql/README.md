# swc_next_formatter_graphql

Format operations, fragments and schemas while retaining comments and block
string values. The [formatting API](src/lib.rs) accepts a whole document or
a selection of definitions.

Use the [event parser](../swc_graphql_parser) to inspect incomplete input
when a syntax error prevents formatting.

## Testing

```sh
cargo test --locked -p swc_next_formatter --test api graphql
```
