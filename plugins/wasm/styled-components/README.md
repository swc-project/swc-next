# @swc-next/styled-components

A port of the [SWC styled-components plugin](https://github.com/swc-project/plugins/tree/ee9c43225d290616051b14fa810447d80aa7d5ae/packages/styled-components) to SWC Next's flat AST and Wasm plugin runtime. It generates stable SSR component IDs and display names, minifies CSS, lowers tagged templates and JSX `css` props, and optionally annotates pure calls. Run it **before** JSX and TypeScript lowering.

## Usage

With nightly Rust and `rust-src` installed, build the guest from `plugins/wasm/styled-components`:

```sh
cargo +nightly build-wasm-plugin
```

From the workspace root, load `target/wasm32-unknown-unknown/wasm-release/swc_next_styled_components.wasm` with the SWC Next plugin host. Pass an empty string or `{}` for the upstream defaults, or a JSON object such as `{"namespace":"shop","pure":true}`. Supply the input filename when importing the AST to include it in display names. This guest does not use the legacy `@swc/core` plugin ABI. The npm package is private.

As in the upstream transform, JSX `css` prop wrappers are hoisted: use module-scope component targets and keep function interpolations independent of render-local bindings. Other dynamic interpolations are passed through JSX props at render time. JSX evaluated during module initialization can read a wrapper before it is initialized, just as in the upstream plugin.

Rust callers can use [`transform` and `Config`](src/lib.rs) directly.

## Testing

```sh
cargo test --locked -p swc_next_styled_components
```
