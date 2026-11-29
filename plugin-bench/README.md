# SWC Next Transform Plugin Benchmark

Compare JavaScript, Native, and Wasm transform plugins through the same release build of `@swc-next/core` on Node.js. These results describe this experimental implementation and these workloads, not the inherent speed of the three languages or runtimes.

## Plugin Paths

| Path | Execution model |
| --- | --- |
| JS (`plugins`) | Converts the Rust AST to ESTree and back. Same-stage visitors can share one walk. |
| Native (`nativePlugins`) | A dynamic library borrows a read-only AST projection via the [C ABI](../crates/swc/include/README.md) and submits edits for the host to validate and apply. |
| Wasm (`wasmPlugins`) | A [Wasm guest](../crates/swc/include/wasm-transform-plugins.md) runs the same Rust plugin logic as Native. Each pass gets a fresh instance with a copy of the projection and returns an edit buffer. Compiled modules are cached in memory only. |

All three options are available on the native Node.js bindings for `@swc-next/core` and `@swc-next/transformer`. Select **one** plugin kind per transform; the benchmark does not mix them in a call. Neither Native nor Wasm plugins directly modify Rust AST memory. Only load trusted plugins.

Plugin sources are grouped by workload under [`plugins/`](plugins/): `styled`, `react`, `env`, and `empty`. Each directory has `js.mjs`, `native.rs`, and `wasm.rs`; the two Rust entry points share the workload's `logic.rs`. The real and controlled styled-components scenarios use the same `styled` plugin, and `chain` runs `styled`, `react`, and `env` together.

## Benchmarks

- **Warm plugin:** Measures the plugin's work on prepared input. JS walks and edits ESTree; Native/Wasm scan the AST projection, match nodes, and build an edit buffer. This excludes preparing or transferring the input and applying Native/Wasm edits to the host AST.
- **Warm plugin routine:** Measures the entire plugin hook, including **Warm plugin**. JS includes the Rust ↔ ESTree round trip. Native/Wasm include cache lookup, building the projection, and transferring, validating, and applying edits. Wasm also creates a fresh instance and copies the input on each pass. Warm runs reuse the loaded Native library and compiled Wasm module; first load and compilation are not counted here.
- **Warm end-to-end:** Measures the full `transformSync` call, including parsing and code generation, with an uninstrumented build.

<!-- benchmark-results:start -->

Measured 2026-11-29 (UTC) on macOS 26.6.2 (arm64), Apple M5 Max, 18 logical CPUs, 64 GiB RAM; Node v24.20.0, rustc 1.100.0 (0ef1bc386 2026-11-09).

5,928 samples. Values are p50; warm columns are milliseconds per corpus, and cold is milliseconds per first call in a new Node process. Lower is better. Each chart panel has its own scale.

### Styled-components (React Boilerplate)

**Corpus:** 87 files, 57,051 bytes.

![Styled-components (React Boilerplate) latency chart](results/charts/styled-real.svg)

| Path | Warm plugin | Warm plugin routine | Warm end-to-end | End-to-end vs. Native | Cold first call |
| --- | ---: | ---: | ---: | ---: | ---: |
| No plugin | — | — | 0.321 | 0.64× | 0.373 |
| JS | 0.160 | 0.915 | 1.459 | 2.91× | 1.713 |
| Native | 0.015 | 0.123 | 0.501 | 1.00× | 0.799 |
| Wasm | 0.136 | 1.711 | 2.099 | 4.19× | 15.926 |

### Styled-components (controlled)

**Corpus:** 8 files, 48,988 bytes.

![Styled-components (controlled) latency chart](results/charts/styled.svg)

| Path | Warm plugin | Warm plugin routine | Warm end-to-end | End-to-end vs. Native | Cold first call |
| --- | ---: | ---: | ---: | ---: | ---: |
| No plugin | — | — | 0.209 | 0.57× | 0.394 |
| JS | 0.178 | 0.701 | 0.979 | 2.68× | 1.997 |
| Native | 0.013 | 0.136 | 0.365 | 1.00× | 0.792 |
| Wasm | 0.162 | 0.530 | 0.753 | 2.06× | 15.817 |

### React JSX attribute removal

**Corpus:** 95 files, 106,039 bytes.

![React JSX attribute removal latency chart](results/charts/react.svg)

| Path | Warm plugin | Warm plugin routine | Warm end-to-end | End-to-end vs. Native | Cold first call |
| --- | ---: | ---: | ---: | ---: | ---: |
| No plugin | — | — | 0.544 | 0.64× | 0.389 |
| JS | 0.294 | 1.505 | 2.302 | 2.71× | 1.692 |
| Native | 0.014 | 0.250 | 0.851 | 1.00× | 0.793 |
| Wasm | 0.071 | 1.981 | 2.615 | 3.07× | 11.971 |

### `import.meta.env` replacement

**Corpus:** 8 files, 48,988 bytes.

![import.meta.env replacement latency chart](results/charts/env.svg)

| Path | Warm plugin | Warm plugin routine | Warm end-to-end | End-to-end vs. Native | Cold first call |
| --- | ---: | ---: | ---: | ---: | ---: |
| No plugin | — | — | 0.208 | 0.60× | 0.401 |
| JS | 0.239 | 0.737 | 0.957 | 2.78× | 1.953 |
| Native | 0.015 | 0.129 | 0.344 | 1.00× | 0.821 |
| Wasm | 0.058 | 0.412 | 0.631 | 1.83× | 12.842 |

### Three-plugin chain

**Corpus:** 8 files, 48,988 bytes.

![Three-plugin chain latency chart](results/charts/chain.svg)

| Path | Warm plugin | Warm plugin routine | Warm end-to-end | End-to-end vs. Native | Cold first call |
| --- | ---: | ---: | ---: | ---: | ---: |
| No plugin | — | — | 0.207 | 0.34× | 0.399 |
| JS | 0.282 | 0.772 | 1.047 | 1.71× | 2.184 |
| Native | 0.034 | 0.389 | 0.612 | 1.00× | 1.388 |
| Wasm | 0.241 | 1.264 | 1.475 | 2.41× | 36.991 |

### Empty plugin

**Corpus:** 8 files, 48,988 bytes.

![Empty plugin latency chart](results/charts/empty.svg)

| Path | Warm plugin | Warm plugin routine | Warm end-to-end | End-to-end vs. Native | Cold first call |
| --- | ---: | ---: | ---: | ---: | ---: |
| No plugin | — | — | 0.206 | 0.66× | 0.400 |
| JS | 0.145 | 0.637 | 0.872 | 2.79× | 1.723 |
| Native | 0.000 | 0.099 | 0.312 | 1.00× | 0.825 |
| Wasm | 0.005 | 0.344 | 0.553 | 1.77× | 11.160 |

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
- **Warm:** Five independent Node processes per release build, with 8 warmup and 24 measured rounds per process, 3 corpus repeats per sample, and rotating scenario, engine and input order. Warm plugin and Warm plugin routine use instrumented builds. No values are computed by subtracting the baseline.
- **Cold:** Seven fresh Node processes per scenario/path. First call includes plugin loading, compilation where applicable, and execution. Node start, binding import and input loading are excluded from that call, with process and binding-import timings reported separately. OS disk caches are not flushed.
