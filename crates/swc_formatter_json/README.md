# swc_next_formatter_json

Format JSON and JSONC or apply strict JSON layout to a package manifest.
The [formatting API](src/lib.rs) accepts a complete file or a selection.

Choose the source kind from the filename when formatting a manifest.
Field sorting is opt-in because reordering export conditions can affect
module resolution.

## Testing

```sh
cargo test --locked -p swc_next_formatter --test api json
```
