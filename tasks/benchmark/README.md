# Benchmarks

Performance benchmarks for SWC Next's parser, AST traversal, semantic analysis,
type stripping, minification, code generation, formatter, Markdown parsing and formatting,
and compiler pipelines. Run commands from the workspace root.

## Wall time

```sh
cargo bench -p benchmark --bench parser
```

Select `visit`, `semantic`, `type_strip`, `minifier`, `codegen`, `formatter`, or `markdown`
instead of `parser` for those components. The `codegen` benchmark measures the default,
`minify`, and `sourcemap` generator options on a parsed AST. The `formatter` target measures
JS/TS formatting with the Prettier options and Markdown formatting of a parsed AST. Parsing is
not measured.

The `markdown` benchmarks parse and format the three Markdown [documents](fixtures/markdown)
and three generated documents with many tables, dense inline syntax, and nested containers.
They also measure the Extended dialect, wrapped prose, formatted code fences, and a range
format.

The [CodSpeed workflow](../../.github/workflows/codspeed.yml) measures the
`parser`, `visit`, `semantic`, `minifier`, `codegen`, `formatter`, and `markdown` benchmarks on
CodSpeed Macro Runners for every push to `main`. It runs on an AMD Ryzen 9950X (x86_64) runner
and on an Arm Cortex-A72 (arm64) runner. A manual dispatch measures the selected branch. Pull
requests run only when they have the `Codspeed`
label, including when the label is added. CodSpeed must be enabled for the
repository, and the organization's runner group must allow this public
repository to use Macro Runners.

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

For the JavaScript N-API boundary, use [JavaScript API Gungraun](js/README.md).

The Markdown parser and formatter use the same three [documents](fixtures/markdown).
The formatter receives a parsed document and preserves fenced code as plain text.

```sh
cargo bench --locked -p benchmark --bench gungraun -- --allow-aslr=yes '*::bench_markdown::*'
```

## Pipeline simulator

```sh
TARGET=next cargo run -p benchmark --release --example rspack_simulator
```

Use `TARGET=oxc` for the Oxc pipeline. Add `--features tracy` to collect a Tracy profile.

## Transformer example

```sh
TARGET=next cargo run -p benchmark --release --example transformer_comparison
```

Use `TARGET=oxc` or `TARGET=swc` for the other implementations.
