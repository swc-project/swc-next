#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::{env::consts::ARCH, fmt::Write as _, hint::black_box};

use criterion::{Criterion, criterion_group, criterion_main};
use swc_next_formatter::markdown::{self, FormatOptions, ProseWrap};
use swc_next_markdown_parser::{Dialect, ParseOptions, parse, parse_with_options};

const BIOME_README: &str = include_str!("../fixtures/markdown/biome-readme.zh-CN.md");
const PRETTIER_OPTIONS: &str = include_str!("../fixtures/markdown/prettier-options.md");
const NIX_CHANGELOG: &str = include_str!("../fixtures/markdown/nix-changelog.md");

/// The documents that every benchmark measures. The three files are real
/// documents. The generated documents each stress one area of the parser and
/// the formatter: GFM tables, dense inline syntax, and nested containers.
fn documents() -> Vec<(&'static str, String)> {
    vec![
        ("biome-readme", BIOME_README.to_owned()),
        ("prettier-options", PRETTIER_OPTIONS.to_owned()),
        ("nix-changelog", NIX_CHANGELOG.to_owned()),
        ("tables", tables()),
        ("inline", inline()),
        ("nested", nested()),
    ]
}

/// Many GFM tables with aligned columns, inline content, and CJK text.
fn tables() -> String {
    let mut out = String::new();
    for table in 0..40 {
        writeln!(out, "## Table {table}\n").unwrap();
        out.push_str("| Name | Kind | Default | 説明 | Since |\n");
        out.push_str("| :--- | :---: | ---: | --- | :-- |\n");
        for row in 0..30 {
            writeln!(
                out,
                "| `option{table}_{row}` | **boolean** | `{}` | オプション {row} の説明 _emphasis_ | v{}.{} |",
                row % 2 == 0,
                table % 5,
                row % 10,
            )
            .unwrap();
        }
        out.push('\n');
    }
    out
}

/// Paragraphs with dense emphasis, code spans, links, references, autolinks,
/// escapes, entities, and inline HTML.
fn inline() -> String {
    let mut out = String::new();
    for paragraph in 0..400 {
        writeln!(
            out,
            "Item {paragraph} has *emphasis*, **strong text**, _under_score_, `code {paragraph}`, \
             [a link](https://example.com/{paragraph} \"Title {paragraph}\"), [a reference][ref{}],\n\
             an autolink <https://example.com/auto/{paragraph}>, \\*escaped\\* text, &amp; &copy; \
             entities, <kbd>Ctrl</kbd>+<kbd>C</kbd>, ***nested *emphasis* inside***, and\n\
             ![an image](https://example.com/{paragraph}.png) at the end of the sentence.\n",
            paragraph % 50,
        )
        .unwrap();
    }
    for reference in 0..50 {
        writeln!(
            out,
            "[ref{reference}]: https://example.com/ref/{reference} \"Reference {reference}\""
        )
        .unwrap();
    }
    out
}

/// Nested bullet and ordered lists with block quotes, fenced code, and loose
/// items.
fn nested() -> String {
    let mut out = String::new();
    for section in 0..60 {
        writeln!(out, "# Section {section}\n").unwrap();
        for item in 0..4 {
            writeln!(out, "- Item {item} of section {section}").unwrap();
            writeln!(out, "  1. Ordered child with `code`").unwrap();
            writeln!(out, "     - Grandchild with a [link](https://example.com)").unwrap();
            writeln!(out, "       > Quoted text in a list item").unwrap();
            writeln!(out, "       > that continues on a second line.").unwrap();
            writeln!(out, "       >").unwrap();
            writeln!(out, "       > - A list inside the quote").unwrap();
            writeln!(out, "       > - with two items").unwrap();
            writeln!(out, "  2. Second ordered child\n").unwrap();
            writeln!(out, "     Loose paragraph in the second child.\n").unwrap();
            writeln!(out, "     ```js").unwrap();
            writeln!(
                out,
                "     const value = {{ section: {section}, item: {item} }};"
            )
            .unwrap();
            writeln!(out, "     ```\n").unwrap();
        }
        out.push_str("> Top-level quote\n>\n> > Nested quote with **strong** text\n\n");
    }
    out
}

/// Formatter options that keep fenced code as plain text, so that the
/// benchmarks measure only the Markdown formatter.
fn plain_options() -> FormatOptions {
    let mut options = FormatOptions::default();
    options.embedded.enabled = false;
    options
}

fn bench_parser(c: &mut Criterion) {
    let extended = ParseOptions {
        dialect: Dialect::Extended,
        ..ParseOptions::default()
    };
    for (name, source) in documents() {
        let source = source.as_str();
        c.bench_function(&format!("{name}/markdown/parser/{ARCH}"), |b| {
            b.iter_with_large_drop(|| parse(black_box(source)))
        });
        c.bench_function(&format!("{name}/markdown/parser/extended/{ARCH}"), |b| {
            b.iter_with_large_drop(|| parse_with_options(black_box(source), extended))
        });
    }
}

fn bench_formatter(c: &mut Criterion) {
    let plain = plain_options();
    let wrap = FormatOptions {
        syntax: markdown::SyntaxOptions {
            prose_wrap: ProseWrap::Always,
            ..plain.syntax
        },
        ..plain
    };
    for (name, source) in documents() {
        let ast = parse(&source);
        c.bench_function(&format!("{name}/markdown/formatter/{ARCH}"), |b| {
            b.iter_with_large_drop(|| markdown::format_ast(black_box(&ast), plain).unwrap())
        });
        c.bench_function(
            &format!("{name}/markdown/formatter/prose-wrap/{ARCH}"),
            |b| b.iter_with_large_drop(|| markdown::format_ast(black_box(&ast), wrap).unwrap()),
        );
        // Parse and format the source, as a caller without an AST does.
        c.bench_function(&format!("{name}/markdown/format/{ARCH}"), |b| {
            b.iter_with_large_drop(|| markdown::format(black_box(&source), plain).unwrap())
        });
    }
}

/// Formats the JavaScript and TypeScript code fences with the built-in
/// formatters.
fn bench_embedded(c: &mut Criterion) {
    let options = FormatOptions::default();
    for (name, source) in [
        ("prettier-options", PRETTIER_OPTIONS.to_owned()),
        ("nested", nested()),
    ] {
        let ast = parse(&source);
        c.bench_function(&format!("{name}/markdown/formatter/embedded/{ARCH}"), |b| {
            b.iter_with_large_drop(|| markdown::format_ast(black_box(&ast), options).unwrap())
        });
    }
}

/// Formats a selection in the middle of a large document, as an editor does
/// for a range format request.
fn bench_range(c: &mut Criterion) {
    let ast = parse(NIX_CHANGELOG);
    // Start and end the selection at line starts, which are character
    // boundaries.
    let line_start = |offset: usize| offset + NIX_CHANGELOG[offset..].find('\n').unwrap() + 1;
    let start = line_start(NIX_CHANGELOG.len() / 2);
    let range = start..line_start(start + 4096);
    let options = plain_options();
    c.bench_function(
        &format!("nix-changelog/markdown/format-range/{ARCH}"),
        |b| {
            b.iter_with_large_drop(|| {
                markdown::format_ast_range(black_box(&ast), range.clone(), options).unwrap()
            })
        },
    );
}

criterion_group!(
    benches,
    bench_parser,
    bench_formatter,
    bench_embedded,
    bench_range
);
criterion_main!(benches);
