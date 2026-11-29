# SWC Next Transform Plugin Benchmark

Compare JavaScript, Native, and Wasm transform plugins through the same release build of `@swc-next/core` on Node.js. These results describe this experimental implementation and these workloads, not the inherent speed of the three languages or runtimes.

## Plugin Paths

| Path | Execution model |
| --- | --- |
| JS (`plugins`) | Converts the Rust AST to ESTree and back. Same-stage visitors can share one walk. |
| Native (`nativePlugins`) | A Rust `cdylib` built with [`swc_next_plugin`](../crates/swc_plugin) mutates the host `AstCtx` directly in place with zero AST copies, forwarding allocations to the host allocator via the [v2 Native ABI](../crates/swc/include/README.md). |
| Wasm (`wasmPlugins`) | A sandboxed [Wasm guest](../crates/swc/include/wasm-transform-plugins.md) runs the exact same `swc_next_plugin` + `swc_next_ecma_ast` logic as Native. Each pass runs in a fresh pooled Wasmtime instance (`InstancePre` + `PoolingAllocationConfig`) over a full `ffi2` AST buffer, with copy-on-write mutation, full host schema validation, and multi-pass buffer passthrough. Compiled modules are cached in memory only. |

All three options are available on the native Node.js bindings for `@swc-next/core` and `@swc-next/transformer`, support `afterParse` / `beforeCodegen` stages, and operate on the full JS/TS/JSX AST. Select **one** plugin kind per transform; the benchmark does not mix them in a call. Native plugins run in-process with direct mutable access to the host AST and must be trusted.

Plugin sources are grouped by workload under [`plugins/`](plugins/): `styled`, `react`, `env`, and `empty`. Each directory has `js.mjs` plus a Rust crate (`Cargo.toml` + `src/lib.rs`) using `swc_next_plugin` that compiles to both Native and Wasm. The real and controlled styled-components scenarios use the same `styled` plugin, and `chain` runs `styled`, `react`, and `env` together.

## Benchmarks

- **Warm plugin:** Measures the plugin's work on prepared input. JS walks and edits ESTree; Native traverses and mutates the host `Ast` directly in place; Wasm traverses the zero-copy borrowed full AST and (when edits occur) mutates a copy-on-write arena `Ast`.
- **Warm plugin routine:** Measures the entire plugin hook, including **Warm plugin**. JS includes the Rust ↔ ESTree round trip. Native includes cache lookup and the direct in-place callback. Wasm includes cache lookup, full `ffi2` AST serialization, pooled Wasmtime instantiation, input write, guest execution, and (when modified) full host schema validation and arena materialization. Warm runs reuse the loaded Native library and compiled/pre-linked Wasm module; first load and compilation are not counted here.
- **Warm end-to-end:** Measures a full corpus pass after warmup, including parsing and code generation, with an uninstrumented build.
- **Cold end-to-end:** Measures the first full corpus pass in a fresh Node process with the same uninstrumented build.

<!-- benchmark-results:start -->

Measured 2026-11-29 (UTC) on macOS 26.6.2 (arm64), Apple M5 Max, 18 logical CPUs, 64 GiB RAM; Node v24.20.0, rustc 1.100.0 (0ef1bc386 2026-11-09).

6,480 samples. Values are arithmetic means in milliseconds per corpus. Cold end-to-end is the first full corpus pass in a fresh Node process; Warm end-to-end measures the same files after warmup. Both exclude process startup, binding import, and input loading. Lower is better. Each chart panel has its own scale.

### Styled-components (React Boilerplate)

**Corpus:** 87 files, 57,051 bytes.

![Styled-components (React Boilerplate) latency chart](results/charts/styled-real.svg)

| Path | Warm plugin | Warm plugin routine | Warm end-to-end | End-to-end vs. Native | Cold end-to-end |
| --- | ---: | ---: | ---: | ---: | ---: |
| No plugin | — | — | 0.325 | 0.80× | 1.248 |
| JS | 0.160 | 0.911 | 1.484 | 3.67× | 8.325 |
| Native | 0.009 | 0.021 | 0.405 | 1.00× | 1.825 |
| Wasm | 0.028 | 0.954 | 1.402 | 3.47× | 31.138 |

### Styled-components (controlled)

**Corpus:** 8 files, 48,988 bytes.

![Styled-components (controlled) latency chart](results/charts/styled.svg)

| Path | Warm plugin | Warm plugin routine | Warm end-to-end | End-to-end vs. Native | Cold end-to-end |
| --- | ---: | ---: | ---: | ---: | ---: |
| No plugin | — | — | 0.211 | 0.85× | 0.808 |
| JS | 0.179 | 0.729 | 0.998 | 4.02× | 7.623 |
| Native | 0.014 | 0.015 | 0.248 | 1.00× | 1.302 |
| Wasm | 0.079 | 0.446 | 0.689 | 2.77× | 30.315 |

### React JSX attribute removal

**Corpus:** 95 files, 106,039 bytes.

![React JSX attribute removal latency chart](results/charts/react.svg)

| Path | Warm plugin | Warm plugin routine | Warm end-to-end | End-to-end vs. Native | Cold end-to-end |
| --- | ---: | ---: | ---: | ---: | ---: |
| No plugin | — | — | 0.555 | 0.84× | 1.535 |
| JS | 0.297 | 1.524 | 2.309 | 3.49× | 11.109 |
| Native | 0.034 | 0.047 | 0.662 | 1.00× | 2.169 |
| Wasm | 0.240 | 1.444 | 2.144 | 3.24× | 39.540 |

### `import.meta.env` replacement

**Corpus:** 8 files, 48,988 bytes.

![import.meta.env replacement latency chart](results/charts/env.svg)

| Path | Warm plugin | Warm plugin routine | Warm end-to-end | End-to-end vs. Native | Cold end-to-end |
| --- | ---: | ---: | ---: | ---: | ---: |
| No plugin | — | — | 0.211 | 0.89× | 0.825 |
| JS | 0.237 | 0.740 | 0.995 | 4.21× | 7.536 |
| Native | 0.018 | 0.019 | 0.236 | 1.00× | 1.336 |
| Wasm | 0.185 | 0.533 | 0.752 | 3.18× | 40.776 |

### Three-plugin chain

**Corpus:** 8 files, 48,988 bytes.

![Three-plugin chain latency chart](results/charts/chain.svg)

| Path | Warm plugin | Warm plugin routine | Warm end-to-end | End-to-end vs. Native | Cold end-to-end |
| --- | ---: | ---: | ---: | ---: | ---: |
| No plugin | — | — | 0.210 | 0.77× | 0.812 |
| JS | 0.283 | 0.779 | 1.068 | 3.89× | 8.510 |
| Native | 0.049 | 0.052 | 0.274 | 1.00× | 1.901 |
| Wasm | 0.438 | 1.464 | 1.695 | 6.18× | 103.150 |

### Empty plugin

**Corpus:** 8 files, 48,988 bytes.

![Empty plugin latency chart](results/charts/empty.svg)

| Path | Warm plugin | Warm plugin routine | Warm end-to-end | End-to-end vs. Native | Cold end-to-end |
| --- | ---: | ---: | ---: | ---: | ---: |
| No plugin | — | — | 0.208 | 0.96× | 0.800 |
| JS | 0.144 | 0.643 | 0.903 | 4.18× | 6.527 |
| Native | 0.000 | 0.002 | 0.216 | 1.00× | 1.171 |
| Wasm | 0.000 | 0.125 | 0.345 | 1.59× | 15.055 |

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
