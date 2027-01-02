# Benchmarks

Performance benchmarks for SWC Next's parsers and formatters, AST traversal,
semantic analysis, type stripping, minification, code generation, and compiler
pipelines. Run commands from the workspace root.

## Wall time

```sh
cargo bench -p benchmark --bench parser
```

Other compiler targets include `visit`, `semantic`, `type_strip`, `minifier`,
`codegen` and `formatter`.
The `codegen` benchmark measures the default,
`minify`, and `sourcemap` generator options on a parsed AST. The `formatter` target formats
parsed JS/TS programs with the Prettier options.

### Event parsers and formatters

Use `css`, `graphql`, `json`, `markdown`, `markup`, `toml` or `yaml` to compare event
parsing with full source formatting on the same [fixtures](fixtures).
The parser benchmark consumes events without retaining a tree. Full source
formatting includes parsing and printing. The [CSS example](css.md) also
measures allocations.

```sh
cargo bench --locked -p benchmark --bench markdown
```

The [Markdown benchmark](benches/markdown.rs) measures entity callbacks and
prose wrapping separately. Compare `parse/entities` with `parse` on the
same file. Use `format/prose-wrap` to measure width-based paragraph
wrapping. The [markup benchmark](benches/markup.rs) includes embedded
languages for each template dialect. The [TOML benchmark](benches/toml.rs)
covers Cargo and Python manifests and a git-cliff configuration with a
multiline template.

### Running in CI

The [CodSpeed workflow](../../.github/workflows/codspeed.yml) measures the
`parser`, `visit`, `semantic`, `minifier`, `codegen`, `formatter`, `css`, `graphql`, `json`,
`markdown`, `markup`, `toml`, and `yaml` benchmarks on CodSpeed Macro Runners. GitHub-hosted runners build the
benchmarks, so the Macro Runners only run them. Pushes to `main` run on arm64. Manual
dispatches and pull requests with the `Codspeed` label run on x86_64 and arm64.
CodSpeed must be enabled for the repository, and the organization's runner
group must allow this public repository to use Macro Runners.

The CodSpeed benchmark IDs end with the target architecture, such as
`jquery/parser/new/x86_64`, so the two runners report separate benchmarks.

The [Paired Wall Time workflow](../../.github/workflows/paired-walltime.yml) compares a
`base` and a `head` revision without CodSpeed. It runs only by manual dispatch, for the
`optimize-performance` skill. Each architecture builds both revisions on one
GitHub-hosted runner (`ubuntu-24.04` for x86_64, `ubuntu-24.04-arm` for arm64) and
runs them in alternating rounds, so both see the same runner noise. By default it
measures only the targets that depend on a changed file:

```sh
gh workflow run paired-walltime.yml -f base=<base-sha> -f head=<head-sha>
```

The job summary and the `paired-walltime-<arch>` artifact contain the results. Add
`-f targets=all` or `-f rounds=<even number>` to change the targets or the number of
rounds. The workflow must exist on the default branch before it can be dispatched.

## Memory allocations

`cargo allocs` runs the [same cases](src/workloads.rs) as Gungraun and writes
JSON to standard output. Each case runs in a fresh process without Valgrind.
Only the benchmark thread is measured. Argument setup and destruction of
the returned value are outside the measurement.

```sh
cargo allocs
cargo allocs -- parser::bench_javascript::three
```

The [Profile Performance workflow](../../.github/workflows/profile-perf.yml)
caches measurements for each `main` commit. The job summary and PR comment
show heap and arena allocation counts beside instruction counts. Both counts
exclude reallocations. A zero means no allocations were observed. A dash
marks an unavailable measurement, including a revision that predates the
allocation runner.

Within each group, a change of at least 0.1% in instructions, heap allocations
or arena allocations keeps the row visible. Smaller changes and unchanged
rows are collapsed. Both tables sort by the absolute difference in raw
instruction counts (Ir), largest first. If every row is below 0.1%, the
whole table is collapsed. New and removed cases stay visible.

The peak table compares the largest increase in live heap bytes above the
start of each case or part, even when its counts are unchanged. It lists up
to 20 changes by absolute byte difference. Heap metrics exclude arena
backing chunks. Process RSS and allocations on other threads are outside
the measurement.

Metric changes do not fail CI. The artifact retains both revisions' JSON
for 90 days, including reallocation counts, heap bytes allocated (including
growth) and arena bytes in use at reset or drop.

## Instructions and profiles

On Linux with Valgrind and the `gungraun-runner` version matching the workspace's
Gungraun dependency:

```sh
cargo bench --locked -p benchmark --bench gungraun -- --allow-aslr=yes
```

The Profile Performance workflow also compares Gungraun instruction counts for
every pull request and manual run.

The `transform` group measures V1 and V2 from a parsed AST to a tree ready for
code generation. Both include name resolution, TypeScript, JSX, Refresh,
decorators, global substitutions, ES2015 lowering, core-js usage detection
and module conversion. V2 also normalizes the input and builds its semantic
model inside the measurement. Setup, parsing and printing are excluded.
Both use SystemJS for the kitchen sink's top-level await and CommonJS for
the other inputs. Run on Linux with Valgrind or smoke-test without it.

```sh
cargo bench --locked -p benchmark --bench gungraun -- --allow-aslr=yes '*::transform::*'
cargo test --locked -p benchmark --bench gungraun -- --test '*::transform::*'
```

The parser and formatter groups share [language filters](src/workloads.rs).
For Markdown, both runners measure the same default source formatter,
including parsing, embedded languages, layout and printing. The parser
group measures event parsing separately. Use `bench_json*` to select both
JSON and JSONC.

```sh
cargo bench --locked -p benchmark --bench gungraun -- --allow-aslr=yes '*::bench_markdown::*'
```

## Input growth

The opt-in [growth workloads](benches/growth/cases.rs) vary input size
for event parsing and formatting, Vue recovery, JavaScript call chains
and TypeScript interfaces. Both runners exclude input generation.
The Markdown range case includes finding the affected blocks and printing
the replacement.

```sh
cargo bench --locked -p benchmark --features growth --bench growth
cargo bench --locked -p benchmark --features growth --bench growth_ir -- --allow-aslr=yes
```

Match the operation and size index across the two runners. Use
`cargo test --locked -p benchmark --features growth --bench growth -- --test`
to list input byte counts and check the Markdown selection and Vue recovery
without timing. Compare wall time and simulated instructions (`Ir`) per
input byte. A rising cost can reflect more events or output per byte as
well as repeated scans.

## Plugin transforms

The comparison runs the same fixture selection through both JS plugin APIs,
a Rust Wasm plugin and the same Rust visitor compiled natively.
It reports parse, plugin, print and total times, plus JS WebAssembly plugin load
time. Plugin load includes validation, relinking, module compilation, and instance creation. The Wasm plugin time includes the AST transfers
between the Wasm host and the Wasm AST provider.

```sh
pnpm install --frozen-lockfile
pnpm --filter @swc-next/core build:js
pnpm --filter @swc-next/core build --release
pnpm --filter @swc-next/core-ffi2 build:ffi2 --release
(cd plugins/wasm && cargo +nightly build-wasm-plugin -p benchmark-wasm-plugin)
cargo run --locked -p bridge_cli -- build wasm-plugin-js \
  --output-dir target/benchmark-wasm-plugin-js --profile wasm-release
cargo build --locked -p benchmark-wasm-plugin --features compare --release
node tasks/benchmark/wasm-plugin/compare.mjs ./target/release/benchmark-wasm-plugin \
  ./target/wasm32-unknown-unknown/wasm-release/benchmark_wasm_plugin.wasm
```

Building Wasm plugins from source requires `rustup toolchain install nightly --profile minimal --component rust-src`.
The AST provider is bundled into `swc_next`. Regenerate it with
`cargo run --locked -p ast_tools` in a separate invocation from the guest
build. The generator builds the provider with the default native AST backend.

The Wasm worker reuses the provider AST allocator across inputs. The native path
creates a fresh allocator for each input.

For `react-remove-properties`, rebuild the guest with its matching feature and
pass the plugin name to the comparison. Its default fixture is `cal.com.tsx`.

```sh
(cd plugins/wasm && cargo +nightly build-wasm-plugin -p benchmark-wasm-plugin --features react-remove-properties)
node tasks/benchmark/wasm-plugin/compare.mjs ./target/release/benchmark-wasm-plugin \
  ./target/wasm32-unknown-unknown/wasm-release/benchmark_wasm_plugin.wasm react-remove-properties
```

Use `JS_PLUGIN_FILES`, `JS_PLUGIN_WARMUP` and `JS_PLUGIN_SAMPLES` to select the
corpus and sample counts. Custom corpora can report differences in raw output,
such as the order of regular expression flags.

To run only the JS WebAssembly benchmark:

```sh
node tasks/benchmark/wasm-plugin-js/run.mjs \
  ./target/wasm32-unknown-unknown/wasm-release/benchmark_wasm_plugin.wasm
```

The JS runtime benchmark uses the same fixture selection and reports the same
parse, plugin, print and total phases, plus plugin load time. Its host parser
and code generator run inside the `bridge_cli`-built Wasm module, while the
plugin itself still uses the relinked single-module runtime.
