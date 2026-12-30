# swc_next_markup_parser

Inspect HTML, XML, Vue, Angular, Astro and Svelte source. The
[parser API](src/lib.rs) exposes element boundaries, attributes, expressions
and template control flow for a whole file or a template fragment.

The stream reflects source order, including omitted tags. It does not
model browser DOM corrections, resolve entities or validate embedded code.

## Testing

```sh
cargo test --locked -p swc_next_markup_parser
```
