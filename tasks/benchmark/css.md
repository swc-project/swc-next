# CSS, SCSS and Less benchmarks

The [wall-time benchmark](benches/css.rs) measures event parsing and full
formatting on the same [stylesheets](fixtures/css). The
[allocation example](examples/css.rs) also accepts local files. It chooses
the dialect by extension and checks second-pass stability before measuring.

```sh
cargo bench --locked -p benchmark --bench css
cargo run --locked --release -p benchmark --example css -- tasks/benchmark/fixtures/css/*
```

The example reports median time per operation. `parse` consumes all events.
`format` includes parsing, layout, printing and dropping the result.
A separate pass counts allocation requests and requested bytes. Each
reallocation contributes its full new size. Peak live memory requires a
separate measurement.

## Larger inputs

Compare a file with many short rules against one long declaration.
The parser can buffer an ambiguous prefix until it distinguishes a
declaration from a nested rule. Use the [growth benchmarks](README.md#input-growth)
to compare cost per input byte.

For comparisons with other tools, match input bytes, dialect and timed
stages. Report process startup and file I/O separately. Check the
[conformance results](../testsuite/README.md#formatter-conformance) when
an optimization changes output.
