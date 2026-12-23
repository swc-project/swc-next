# Wasm plugin JS backend tests

Builds a Wasm component that exercises `swc_next_plugin_backend_js` through
`bridge_cli`-injected JavaScript runtime imports. Run commands from the workspace
root.

```sh
cargo run --locked -p bridge_cli -- build wasm-plugin-backend-js \
  --output-dir target/wasm-package/wasm-plugin-backend-js --profile wasm-release
node tasks/test/wasm-plugin-backend-js/run.mjs target/wasm-package/wasm-plugin-backend-js
./node_modules/.bin/rstest run --include "tasks/test/wasm-plugin-backend-js/browser.test.js" \
  --browser --browser.headless
```
