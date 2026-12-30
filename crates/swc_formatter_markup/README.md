# swc_next_formatter_markup

Build layouts for HTML, XML, Vue, Angular, Astro and Svelte. The
[producer](src/lib.rs) uses the [markup parser](../swc_markup_parser)
to distinguish text, attributes, embedded code and template expressions.

Use the [source formatter](../swc_formatter) for whole files or selections
with built-in script and stylesheet formatting.

## Testing

```sh
cargo test --locked -p swc_next_formatter --test api markup
```
