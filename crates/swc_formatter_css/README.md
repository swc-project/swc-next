# swc_next_formatter_css

Format CSS, SCSS and Less. The [producer](src/lib.rs) handles stylesheets,
style attributes and template fragments. Indented Sass is unsupported.

The [source formatter](../swc_formatter) includes YAML and TOML front matter support
and selection edits. See the [CSS benchmarks](../../tasks/benchmark/css.md)
for parsing and formatting measurements.

## Testing

```sh
cargo test --locked -p swc_next_formatter --test api css
```
