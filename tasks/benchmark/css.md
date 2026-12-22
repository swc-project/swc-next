# CSS, SCSS and Less benchmarks

Run the [wall-time benchmark](benches/css.rs) from the workspace root to
measure full formatting (including parsing) on [nine stylesheets](fixtures/css).
The [allocation example](examples/css.rs) accepts the same files or other
local stylesheets. It reads each file once, selects the dialect from its
extension and checks that a second formatting pass leaves the result
unchanged. These steps happen before measurement.

```sh
cargo bench --locked -p benchmark --bench css
cargo run --locked --release -p benchmark --example css -- tasks/benchmark/fixtures/css/*
```

For each file the example reports the median time per operation across
seven batches. The two stages use the same input.

- `parse` consumes every event from `swc_next_css_parser::parse` without
  retaining a tree.
- `format` calls `swc_next_formatter::css::format` with default options.
  It includes parsing, layout, printing and dropping the output.

A separate pass counts allocation, zeroed allocation and reallocation
requests to mimalloc. The byte total includes the full new size of each
reallocation. Peak live memory is a separate metric.

## Larger inputs

With the [Bun CSS corpus](https://github.com/oven-sh/bun/tree/1e1b217e9e616c6527f06b07bed46cd56aac29ff/test/js/bun/css/files)
available locally, compare a stylesheet with many rules to a single long
declaration. Adjust `files` to the location of your checkout.

```sh
files="$HOME/Developer/bun/test/js/bun/css/files"
scratch=$(mktemp -d)
for copies in 1 4 16; do
  python3 -c 'import pathlib, sys; sys.stdout.buffer.write(pathlib.Path(sys.argv[1]).read_bytes() * int(sys.argv[2]))' \
    "$files/bootstrap-4.css" "$copies" > "$scratch/$copies.css"
done
for count in 10000 20000 40000; do
  python3 -c 'import sys; sys.stdout.write("a{font-family:" + "abc," * int(sys.argv[1]) + "xyz}")' \
    "$count" > "$scratch/list-$count.css"
done
target/release/examples/css "$files/bootstrap-4.css" "$files/bulma.min.css" \
  "$scratch"/{1,4,16}.css "$scratch"/list-*.css
```

## Interpreting results

Parser lookahead can grow with one ambiguous declaration or nested rule.
The [CSS Syntax block algorithm](https://www.w3.org/TR/css-syntax/#consume-block-contents),
[CSS Nesting](https://drafts.csswg.org/css-nesting-1/) and the
[custom property ambiguity cases](https://github.com/web-platform-tests/wpt/blob/master/css/css-syntax/custom-property-rule-ambiguity.html)
illustrate why a block can belong to a value. When comparing output, account
for [selector whitespace](https://drafts.csswg.org/selectors-4/#descendant-combinators),
[math expressions](https://drafts.csswg.org/css-values-4/#calc-syntax) and
[custom property serialization](https://drafts.csswg.org/css-variables-1/#serializing-custom-props).
The [unclosed media query regression](https://github.com/oven-sh/bun/pull/50946)
covers incomplete input and punctuation inside comments.
See the [formatter conformance suite](../testsuite/README.md) for snapshot
comparisons covering CSS, SCSS and Less.

For external comparisons, match the timed stages and input bytes. The
[Bun driver](https://github.com/oven-sh/bun/blob/a7733435cf40429e3b35c36072769df2052b80f1/src/lint/driver/fmt/mod.rs#L668)
calls its [Rust CSS formatter](https://github.com/oven-sh/bun/blob/a7733435cf40429e3b35c36072769df2052b80f1/src/format/css/mod.rs).
[Oxfmt 0.83.0](https://www.npmjs.com/package/oxfmt/v/0.83.0) dispatches
stylesheets through `apps/oxfmt/src/core/format.rs`. Report CLI wall time
separately because it includes process startup and I/O.
