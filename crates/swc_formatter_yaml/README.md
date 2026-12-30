# swc_next_formatter_yaml

Format YAML streams while preserving document markers, comments, tags,
anchors and aliases. Use the [formatting API](src/lib.rs) for a whole
stream or a selection of mapping pairs or sequence items.

The [parser](../swc_yaml_parser) tolerates incomplete input. The formatter
rejects structures it cannot print safely.

## Testing

```sh
cargo test --locked -p swc_next_formatter --test api yaml
```
