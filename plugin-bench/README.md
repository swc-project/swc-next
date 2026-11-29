# SWC Next Transform Plugin Benchmark

Compare JavaScript, Native, and Wasm transform plugins through the same release build of `@swc-next/core` on Node.js. These results describe this experimental implementation and these workloads, not the inherent speed of the three languages or runtimes.

## Plugin Paths

| Path | Execution model |
| --- | --- |
| JS (`plugins`) | Converts the Rust AST to ESTree and back. Same-stage visitors can share one walk. |
| Native (`nativePlugins`) | A dynamic library borrows a read-only AST projection via the [C ABI](../crates/swc/include/README.md) and submits edits for the host to validate and apply. |
| Wasm (`wasmPlugins`) | A [Wasm guest](../crates/swc/include/wasm-transform-plugins.md) runs the same Rust plugin logic as Native. Each pass gets a fresh instance with a copy of the projection and returns an edit buffer. Compiled modules are cached in memory only. |

All three options are available on the native Node.js bindings for `@swc-next/core` and `@swc-next/transformer`. Select **one** plugin kind per transform; the benchmark does not mix them in a call. Neither Native nor Wasm plugins directly modify Rust AST memory. Only load trusted plugins.

## Benchmarks

<!-- benchmark-results:start -->
<!-- benchmark-results:end -->

See the [full timing report](results/timings.md) for p10–p90, per-file values, and cold process overhead. The [summary](results/summary.json), [environment and binary hashes](results/environment.json), [raw samples](results/samples.jsonl), and [plain](results/validation-plain.json) / [instrumented](results/validation-instrumented.json) correctness reports are included.

## Run Benchmarks

From the SWC Next repository root on macOS arm64, with Git, Node 24, the repo-pinned pnpm version, Rustup, and Xcode Command Line Tools installed:

```sh
pnpm install --frozen-lockfile
rustup target add wasm32-unknown-unknown

corpus=target/transform-plugin-bench/corpus
mkdir -p "$corpus"
git -C "$corpus" init -q
git -C "$corpus" fetch --depth=1 https://github.com/react-boilerplate/react-boilerplate.git d19099afeff64ecfb09133c06c1cb18c0d40887e
git -C "$corpus" checkout --detach FETCH_HEAD

pnpm exec rslib build --lib core --lib transformer
cargo build --locked --release -p swc_next_core_bridge -p swc_next_transformer_bridge
cp target/release/libswc_next_core_bridge.dylib npm/core/dist/swc-next-core.darwin-arm64.node
cp target/release/libswc_next_transformer_bridge.dylib npm/transformer/dist/swc-next-transformer.darwin-arm64.node
node plugin-bench/build.mjs
cargo build --locked --release -p swc_next_core_bridge --features transform_plugin_timing
cp target/release/libswc_next_core_bridge.dylib target/transform-plugin-bench/instrumented/core.node

node --test npm/core/test/transform-plugins.test.js \
  npm/core/test/native-transform-plugins.test.js npm/core/test/wasm-transform-plugins.test.js
out=target/transform-plugin-bench/results
caffeinate -i node plugin-bench/run.mjs bench "$out"
node plugin-bench/summarize.mjs "$out"
```

The default output stays under `target/`. To refresh the checked-in snapshot, use `out=plugin-bench/results` and pass `--readme` to `summarize.mjs`. To regenerate the published charts and README tables from existing samples without rerunning the benchmark:

```sh
node plugin-bench/summarize.mjs plugin-bench/results --readme
```

## Methodology

- **Inputs:** [React Boilerplate v4.0.0](https://github.com/react-boilerplate/react-boilerplate/tree/d19099afeff64ecfb09133c06c1cb18c0d40887e) (MIT), using 87 `.js` files under `app/` excluding `tests/`; the sources are not vendored. Controlled fixtures exercise match and no-match paths. Styled-components only adds `displayName` to supported tags; it does not implement SSR IDs or CSS processing. JSX removes `data-testid` and `data-test-*` props; env replaces static reads of three fixed keys.
- **Parity:** An independent Babel AST/source-range oracle builds expected output with plugin-free SWC Next. Every path is checked for exact generated code and equivalent reparsed AST, and a lowered runtime fixture checks the observable edits. The JS chain uses one merged walk; Native/Wasm apply three passes in sequence. They produce the same output but may visit different intermediate nodes.
- **Warm:** Five independent Node processes per release build, with 8 warmup and 24 measured rounds per process, 3 corpus repeats per sample, and rotating scenario, engine and input order. Plain builds measure end-to-end `transformSync`; instrumented builds measure in-plugin traversal/matching/edit generation and the full plugin stage, which also includes boundary conversion and host edit application. JS walks ESTree; Native/Wasm scan a projection. No values are computed by subtracting the baseline.
- **Cold:** Seven fresh Node processes per scenario/path. First call includes plugin loading, compilation where applicable, and execution. Node start, binding import and input loading are excluded from that call, with process and binding-import timings reported separately. OS disk caches are not flushed.
