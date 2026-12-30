# swc_next_formatter_host

Connect a language-specific document producer to the [printer](../swc_formatter_core).
A [formatting session](src/lib.rs) supplies storage, supports whole files and
selections, and can dispatch embedded code to other producers.

Use the [source formatter](../swc_formatter) for built-in language routing.

## Testing

```sh
cargo test --locked -p swc_next_formatter_host
```
