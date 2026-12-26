#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::{env::consts::ARCH, hint::black_box};

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use swc_next_formatter::markup;
use swc_next_markup_parser::{Dialect, ParseOptions, parse};

const HTML: &[(&str, &str)] = &[
    (
        "vscode-auth",
        include_str!("../fixtures/markup/vscode-auth.html"),
    ),
    (
        "bootstrap-color-modes",
        include_str!("../fixtures/markup/bootstrap-color-modes.html"),
    ),
    (
        "vscode-policy",
        include_str!("../fixtures/markup/vscode-policy.html"),
    ),
];
const XML: &[(&str, &str)] = &[
    (
        "powershell-appx",
        include_str!("../fixtures/markup/powershell-appx.xml"),
    ),
    (
        "powershell-regions",
        include_str!("../fixtures/markup/powershell-regions.xml"),
    ),
    (
        "razor-syntax",
        include_str!("../fixtures/markup/razor-syntax.xml"),
    ),
];
const VUE: &[(&str, &str)] = &[
    (
        "vue-version-select",
        include_str!("../fixtures/markup/vue-version-select.vue"),
    ),
    (
        "vue-header",
        include_str!("../fixtures/markup/vue-header.vue"),
    ),
    (
        "vue-timeline",
        include_str!("../fixtures/markup/vue-timeline.vue"),
    ),
];
const ASTRO: &[(&str, &str)] = &[
    (
        "astro-work",
        include_str!("../fixtures/markup/astro-work.astro"),
    ),
    (
        "starlight-tabs",
        include_str!("../fixtures/markup/starlight-tabs.astro"),
    ),
    (
        "astrowind-home",
        include_str!("../fixtures/markup/astrowind-home.astro"),
    ),
];
const SVELTE: &[(&str, &str)] = &[
    (
        "flowbite-alert",
        include_str!("../fixtures/markup/flowbite-alert.svelte"),
    ),
    (
        "flowbite-command-palette",
        include_str!("../fixtures/markup/flowbite-command-palette.svelte"),
    ),
    (
        "flowbite-split-pane",
        include_str!("../fixtures/markup/flowbite-split-pane.svelte"),
    ),
];
const ANGULAR: &[(&str, &str)] = &[
    (
        "angular-search-history",
        include_str!("../fixtures/markup/angular-search-history.component.html"),
    ),
    (
        "angular-home",
        include_str!("../fixtures/markup/angular-home.component.html"),
    ),
    (
        "angular-navigation",
        include_str!("../fixtures/markup/angular-navigation.component.html"),
    ),
];

fn bench_documents(c: &mut Criterion) {
    let consume_event = |event| {
        black_box(event);
    };
    for (language, dialect, documents) in [
        ("html", Dialect::Html, HTML),
        ("xml", Dialect::Xml, XML),
        ("vue", Dialect::Vue, VUE),
        ("astro", Dialect::Astro, ASTRO),
        ("svelte", Dialect::Svelte, SVELTE),
        ("angular", Dialect::Angular, ANGULAR),
    ] {
        let mut options = markup::FormatOptions::default();
        options.syntax.dialect = dialect;
        for &(name, source) in documents {
            let bytes = source.len() as u64;
            let mut parser = c.benchmark_group(format!("{name}/{language}/parse"));
            parser.throughput(Throughput::Bytes(bytes));
            parser.bench_function(ARCH, |b| {
                b.iter(|| parse(black_box(source), ParseOptions { dialect }, consume_event))
            });
            parser.finish();

            let mut formatter = c.benchmark_group(format!("{name}/{language}/format"));
            formatter.throughput(Throughput::Bytes(bytes));
            formatter.bench_function(ARCH, |b| {
                b.iter_with_large_drop(|| markup::format(black_box(source), options).unwrap())
            });
            formatter.finish();
        }
    }
}

criterion_group!(benches, bench_documents);
criterion_main!(benches);
