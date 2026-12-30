# swc_next_formatter_core

Build and print layout documents independently of the input language.
Use the [writer API](src/lib.rs) to describe groups, indentation and
alternative line breaks. The printer chooses a layout for the available
width.

Use the [source formatter](../swc_formatter) to format an existing file.
The document encoding is experimental.

## Testing

```sh
cargo test --locked -p swc_next_formatter_core
```
