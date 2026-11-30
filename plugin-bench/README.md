# SWC Next Transform Plugin Benchmark

Compare JavaScript, Native, and Wasm transform plugins through the same release build of `@swc-next/core` on Node.js. These results describe this experimental implementation and these workloads, not the inherent speed of the three languages or runtimes.

## Plugin Paths

| Path | Execution model |
| --- | --- |
| JS (`plugins`) | Converts the Rust AST to ESTree and back. Same-stage visitors can share one walk. |
| Native (`nativePlugins`) | A Rust `cdylib` built with [`swc_next_plugin`](../crates/swc_plugin) mutates the host `AstCtx` directly in place with zero AST copies, forwarding allocations to the host allocator via the [v2 Native ABI](../crates/swc/include/README.md). |
| Wasm (`wasmPlugins`) | A sandboxed [Wasm guest](../crates/swc/include/wasm-transform-plugins.md) runs the exact same `swc_next_plugin` + `swc_next_ecma_ast` logic as Native. Each thread reuses a warm Wasmtime `Store` + `Instance` per module (with a 16 MiB linear-memory reset threshold and instant discard on trap/error), writes the full `ffi2` AST directly into guest linear memory without an intermediate host buffer, and runs copy-on-write mutation, full host schema validation, and multi-pass buffer passthrough. Compiled modules are cached in memory only. |

All three options are available on the native Node.js bindings for `@swc-next/core` and `@swc-next/transformer`, support `afterParse` / `beforeCodegen` stages, and operate on the full JS/TS/JSX AST. Select **one** plugin kind per transform; the benchmark does not mix them in a call. Native plugins run in-process with direct mutable access to the host AST and must be trusted.

Plugin sources are grouped by workload under [`plugins/`](plugins/): `styled`, `react`, `env`, and `empty`. Each directory has `js.mjs` plus a Rust crate (`Cargo.toml` + `src/lib.rs`) using `swc_next_plugin` that compiles to both Native and Wasm. The real and controlled styled-components scenarios use the same `styled` plugin, and `chain` runs `styled`, `react`, and `env` together.

## Benchmarks

- **Warm plugin:** Measures the plugin's work on prepared input. JS walks and edits ESTree; Native traverses and mutates the host `Ast` directly in place; Wasm traverses the zero-copy borrowed full AST and (when edits occur) mutates a copy-on-write arena `Ast`.
- **Warm plugin routine:** Measures the entire plugin hook, including **Warm plugin**. JS includes the Rust ↔ ESTree round trip. Native includes cache lookup and the direct in-place callback. Wasm includes thread-local instance lookup, direct `ffi2` AST write into guest linear memory, guest execution, and (when modified) full host schema validation and arena materialization. Warm runs reuse the loaded Native library, compiled/pre-linked Wasm module, and thread-local Wasmtime instance; first load, compilation, and instantiation are not counted here.
- **Warm end-to-end:** Measures a full corpus pass after warmup, including parsing and code generation, with an uninstrumented build.
- **Cold end-to-end:** Measures the first full corpus pass in a fresh Node process with the same uninstrumented build.

<!-- benchmark-results:start -->

Measured 2026-11-30 (UTC) on macOS 26.6.2 (arm64), Apple M5 Max, 18 logical CPUs, 64 GiB RAM; Node v24.20.0, rustc 1.100.0 (0ef1bc386 2026-11-09).

6,480 samples. Values are arithmetic means in milliseconds per corpus. Cold end-to-end is the first full corpus pass in a fresh Node process; Warm end-to-end measures the same files after warmup. Both exclude process startup, binding import, and input loading. Lower is better. Each chart panel has its own scale.

### Styled-components (React Boilerplate)

**Corpus:** 87 files, 57,051 bytes.

![Styled-components (React Boilerplate) latency chart](results/charts/styled-real.svg)

| Path | Warm plugin | Warm plugin routine | Warm end-to-end | End-to-end vs. Native | Cold end-to-end |
| --- | ---: | ---: | ---: | ---: | ---: |
| No plugin | — | — | 0.319 | 0.79× | 1.236 |
| JS | 0.182 | 1.012 | 1.441 | 3.58× | 8.359 |
| Native | 0.010 | 0.025 | 0.402 | 1.00× | 1.813 |
| Wasm | 0.026 | 0.097 | 0.458 | 1.14× | 30.444 |

### Styled-components (controlled)

**Corpus:** 8 files, 48,988 bytes.

![Styled-components (controlled) latency chart](results/charts/styled.svg)

| Path | Warm plugin | Warm plugin routine | Warm end-to-end | End-to-end vs. Native | Cold end-to-end |
| --- | ---: | ---: | ---: | ---: | ---: |
| No plugin | — | — | 0.211 | 0.86× | 0.841 |
| JS | 0.192 | 0.772 | 0.967 | 3.93× | 7.596 |
| Native | 0.015 | 0.017 | 0.246 | 1.00× | 1.326 |
| Wasm | 0.053 | 0.247 | 0.457 | 1.86× | 30.281 |

### React JSX attribute removal

**Corpus:** 95 files, 106,039 bytes.

![React JSX attribute removal latency chart](results/charts/react.svg)

| Path | Warm plugin | Warm plugin routine | Warm end-to-end | End-to-end vs. Native | Cold end-to-end |
| --- | ---: | ---: | ---: | ---: | ---: |
| No plugin | — | — | 0.533 | 0.83× | 1.556 |
| JS | 0.318 | 1.625 | 2.254 | 3.51× | 11.427 |
| Native | 0.035 | 0.050 | 0.641 | 1.00× | 2.229 |
| Wasm | 0.225 | 0.438 | 0.992 | 1.55× | 38.756 |

### `import.meta.env` replacement

**Corpus:** 8 files, 48,988 bytes.

![import.meta.env replacement latency chart](results/charts/env.svg)

| Path | Warm plugin | Warm plugin routine | Warm end-to-end | End-to-end vs. Native | Cold end-to-end |
| --- | ---: | ---: | ---: | ---: | ---: |
| No plugin | — | — | 0.208 | 0.89× | 0.845 |
| JS | 0.253 | 0.795 | 0.967 | 4.14× | 7.741 |
| Native | 0.018 | 0.020 | 0.234 | 1.00× | 1.345 |
| Wasm | 0.165 | 0.348 | 0.542 | 2.32× | 40.829 |

### Three-plugin chain

**Corpus:** 8 files, 48,988 bytes.

![Three-plugin chain latency chart](results/charts/chain.svg)

| Path | Warm plugin | Warm plugin routine | Warm end-to-end | End-to-end vs. Native | Cold end-to-end |
| --- | ---: | ---: | ---: | ---: | ---: |
| No plugin | — | — | 0.209 | 0.76× | 0.824 |
| JS | 0.310 | 0.848 | 1.069 | 3.91× | 8.592 |
| Native | 0.055 | 0.059 | 0.274 | 1.00× | 1.987 |
| Wasm | 0.401 | 0.982 | 1.145 | 4.19× | 105.109 |

### Empty plugin

**Corpus:** 8 files, 48,988 bytes.

![Empty plugin latency chart](results/charts/empty.svg)

| Path | Warm plugin | Warm plugin routine | Warm end-to-end | End-to-end vs. Native | Cold end-to-end |
| --- | ---: | ---: | ---: | ---: | ---: |
| No plugin | — | — | 0.206 | 0.96× | 0.809 |
| JS | 0.158 | 0.712 | 0.881 | 4.12× | 6.677 |
| Native | 0.000 | 0.002 | 0.214 | 1.00× | 1.152 |
| Wasm | 0.000 | 0.010 | 0.218 | 1.02× | 15.148 |

<!-- benchmark-results:end -->

See the [full timing report](results/timings.md) for medians, p10–p90, per-file values, and first-call and process timings. The [summary](results/summary.json), [environment and binary hashes](results/environment.json), [raw samples](results/samples.jsonl), and [plain](results/validation-plain.json) / [instrumented](results/validation-instrumented.json) correctness reports are included.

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

- **Inputs:** [React Boilerplate v4.0.0](https://github.com/react-boilerplate/react-boilerplate/tree/d19099afeff64ecfb09133c06c1cb18c0d40887e) (MIT), using 87 `.js` files under `app/` excluding `tests/`; the sources are not vendored. The controlled corpus is synthetic: five handwritten fixtures cover matches, non-matches, and edge cases, and three generated fixtures repeat the same patterns 8, 32, and 96 times. Styled-components only adds `displayName` to supported tags; it does not implement SSR IDs or CSS processing. JSX removes `data-testid` and `data-test-*` props; env replaces static reads of three fixed keys.
- **Parity:** An independent Babel AST/source-range oracle builds expected output with plugin-free SWC Next. Every path is checked for exact generated code and equivalent reparsed AST, and a lowered runtime fixture checks the observable edits. The JS chain uses one merged walk; Native/Wasm apply three passes in sequence. They produce the same output but may visit different intermediate nodes.
- **Warm:** Five independent Node processes per release build, with 8 warmup and 24 measured rounds per process, 3 corpus repeats per sample, and rotating scenario, engine and input order. Warm plugin and Warm plugin routine use instrumented builds. No values are computed by subtracting the baseline.
- **Cold end-to-end:** Thirty fresh Node processes per scenario/path. Each processes every file in the same corpus as the warm benchmark, once. This includes parsing, code generation, and plugin loading, compilation, and execution where applicable. Process startup, binding import, and input loading are excluded. The first call, binding import, and total child-process time are reported separately. OS disk caches are not flushed.
