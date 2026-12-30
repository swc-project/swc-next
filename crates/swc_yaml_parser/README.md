# swc_next_yaml_parser

Read a YAML stream as collection boundaries, scalars and source markers.
Use the [parser API](src/lib.rs) to inspect the original spelling of tags,
anchors, aliases and comments.

The parser tolerates incomplete input. Callers handle validation, tag
resolution and scalar decoding.

## Testing

```sh
cargo test --locked -p swc_next_yaml_parser
```
