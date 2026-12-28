# Benchmarks

Performance benchmarks for SWC Next's parsers and formatters, AST traversal,
semantic analysis, type stripping, minification, code generation, and compiler
pipelines. Run commands from the workspace root.

## Wall time

```sh
cargo bench -p benchmark --bench parser
```

Select `visit`, `semantic`, `type_strip`, `minifier`, `codegen`, `formatter`, `css`, `graphql`,
`json`, `markdown`, `markup`, or `yaml` instead of `parser` for those components.
The `codegen` benchmark measures the default,
`minify`, and `sourcemap` generator options on a parsed AST. The `formatter` target formats
parsed JS/TS programs with the Prettier options.

The `graphql` target measures parsing and formatting separately for three
[documents](fixtures/graphql) using [Lumink's size ranges](https://github.com/swc-project/lumink/blob/24727afd3527d90b93ae2147320165c03ced5a2a/tools/benchmarks/README.md#inputs).
The parsing benchmark consumes each event without storing it.

| Size | Input | Content |
| --- | --- | --- |
| Small (2.63 KiB) | `base-introspection.graphql` | Apollo Kotlin's schema introspection query and three fragments |
| Medium (7.32 KiB) | `supergraph.graphql` | Apollo supergraph schema |
| Large (29.32 KiB) | `vscode-pull-requests.graphql` | Queries, mutations and fragments from the GitHub Pull Requests extension for VS Code |

```sh
cargo bench --locked -p benchmark --bench graphql
```

The `json` target measures parsing and formatting separately for three JSON and
three JSONC [documents](fixtures/json). The parser emits events without storing
them. The formatter consumes events directly, so its measurement includes parsing.

The `markdown` target measures event parsing and full formatting separately on
three [documents](fixtures/markdown) with the formatter's default syntax.
It also measures wrapped prose on the Nix changelog.
The `parse/entities` case enables separate character reference tokens for
`prettier-options.md`.

The `markup` target uses [18 complete files](fixtures/markup) from
[pinned upstream revisions](../../THIRD_PARTY_NOTICES). The parser benchmark
consumes events without building a tree. The formatter benchmark uses the same
files and includes parsing, embedded languages, layout and printing with the
default options for each dialect.

| Dialect | Small (1 to <4 KiB) | Medium (6 to <18 KiB) | Large (20 to <100 KiB) |
| --- | --- | --- | --- |
| HTML | VS Code sign-in page | Bootstrap color modes | VS Code mock policy server |
| XML | PowerShell package manifest | PowerShell performance regions | Razor syntax definitions |
| Vue | Playground version selector | Playground header | Vue DevTools timeline |
| Astro | Portfolio project page | Starlight tabs | AstroWind home page |
| Svelte | Flowbite alert | Flowbite command palette | Flowbite split panes |
| Angular | Search history | Home page | Navigation menu |

```sh
cargo bench --locked -p benchmark --bench markup
```

The `yaml` target measures parsing and formatting separately for three [documents](fixtures/yaml) from
[Lumink's benchmark corpus](https://github.com/swc-project/lumink/blob/465ba1909e6ba0cb776f5128ad48678919053d65/tools/benchmarks/corpus.tsv#L26-L28).
The parser benchmark consumes events without storing them. The formatter
benchmark includes parsing, layout and printing with the default options.
The small and large inputs are GitHub Actions workflows from Biome and VS Code.
The medium input is a Kubernetes CSI hostpath manifest. All three are embedded
at compile time.

```sh
cargo bench --locked -p benchmark --bench yaml
```

The [CodSpeed workflow](../../.github/workflows/codspeed.yml) measures the
`parser`, `visit`, `semantic`, `minifier`, `codegen`, `formatter`, `css`, `graphql`, `json`,
`markdown`, `markup`, and `yaml` benchmarks on CodSpeed Macro Runners. GitHub-hosted runners build the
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

## Instructions and profiles

On Linux with Valgrind and the `gungraun-runner` version matching the workspace's
Gungraun dependency:

```sh
cargo bench -p benchmark --bench gungraun
```

The Profile Performance workflow also compares Gungraun instruction counts for
every pull request and manual run.

The `transform` group measures the TypeScript, JSX, React Refresh, and ES2022
static block pipeline. Parsing, normalization, and initial semantic analysis run
in setup. Run it on Linux with Valgrind, or smoke-test it without Valgrind:

```sh
cargo bench --locked -p benchmark --bench gungraun -- --allow-aslr=yes '*::transform::*'
cargo test --locked -p benchmark --bench gungraun -- --test '*::transform::*'
```

The `parser` and `formatter` groups measure the same three inputs as the `graphql` wall-time target.

```sh
cargo bench --locked -p benchmark --bench gungraun -- --allow-aslr=yes '*::bench_graphql::*'
```

The `parser` and `formatter` groups use the same six [documents](fixtures/json)
as the `json` wall-time target. The filter below selects both JSON and JSONC.

```sh
cargo bench --locked -p benchmark --bench gungraun -- --allow-aslr=yes '*::bench_json*::*'
```

The `parser` and `formatter` groups use the same 18 documents as the
`markup` wall-time target.

```sh
cargo bench --locked -p benchmark --bench gungraun -- --allow-aslr=yes '*::bench_markup::*'
```

The `parser` and `formatter` groups measure the same three YAML inputs as the
`yaml` wall-time target.

```sh
cargo bench --locked -p benchmark --bench gungraun -- --allow-aslr=yes '*::bench_yaml::*'
```

## Input growth

The opt-in `growth` and `growth_ir` targets run the same workloads with 32, 128,
and 512 repetitions. They exercise CSS, GraphQL, JSON, Markdown, HTML, and YAML
event parsing and source formatting, Vue recovery from unclosed interpolations,
and JavaScript and TypeScript formatting. JavaScript grows the depth of a
single call chain, while TypeScript grows the number of interface fields. The
Markdown range case requests five bytes near the middle and includes finding
and printing the affected blocks. Input generation stays outside both measurements.

```sh
cargo bench --locked -p benchmark --features growth --bench growth
cargo bench --locked -p benchmark --features growth --bench growth_ir -- --allow-aslr=yes
```

Match Gungraun's operation and `size_0`, `size_1`, or `size_2` with the Criterion
ID `operation/size_index/bytes/architecture`. To list the actual UTF-8 byte
counts without timing, run
`cargo test --locked -p benchmark --features growth --bench growth -- --test`.
This also checks the selected Markdown heading and one Vue recovery per `<div>`.
Compare nanoseconds and Callgrind instructions (`Ir`) per input byte across sizes
for each operation. Rising cost per byte can reflect repeated scans or changes
in the number of events or output bytes per input byte.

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
cargo +nightly rustc -Zbuild-std=std,panic_abort --locked -p benchmark-wasm-plugin --lib --crate-type cdylib \
  --config 'target.wasm32-unknown-unknown.rustflags=["-Crelocation-model=pic"]' \
  --target wasm32-unknown-unknown --profile wasm-release -- \
  -Clink-arg=--shared -Clink-arg=-Bsymbolic \
  -Clink-arg=--export-if-defined=__wasm_call_ctors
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
cargo +nightly rustc -Zbuild-std=std,panic_abort --locked -p benchmark-wasm-plugin --lib --crate-type cdylib \
  --config 'target.wasm32-unknown-unknown.rustflags=["-Crelocation-model=pic"]' \
  --target wasm32-unknown-unknown --profile wasm-release --features react-remove-properties -- \
  -Clink-arg=--shared -Clink-arg=-Bsymbolic \
  -Clink-arg=--export-if-defined=__wasm_call_ctors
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

The Markdown parser and formatter use the same three [documents](fixtures/markdown).
The parser benchmark consumes each event without storing it.
The formatter receives a parsed document and preserves fenced code as plain text.

```sh
cargo bench --locked -p benchmark --bench gungraun -- --allow-aslr=yes '*::bench_markdown::*'
```
