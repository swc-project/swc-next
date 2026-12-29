#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::{env::consts::ARCH, hint::black_box};

use criterion::{Criterion, criterion_group, criterion_main};
use swc_next_css_parser::{Dialect, ParseOptions, events, parse};
use swc_next_formatter::css;

const CSS: &[(&str, &str)] = &[
    (
        "starlight-util",
        include_str!("../fixtures/css/starlight-util.css"),
    ),
    (
        "primer-dialog",
        include_str!("../fixtures/css/primer-dialog.css"),
    ),
    ("pico", include_str!("../fixtures/css/pico.css")),
];
const SCSS: &[(&str, &str)] = &[
    ("sass-grid", include_str!("../fixtures/css/sass-grid.scss")),
    (
        "bootstrap-functions",
        include_str!("../fixtures/css/bootstrap-functions.scss"),
    ),
    (
        "bulma-navbar",
        include_str!("../fixtures/css/bulma-navbar.scss"),
    ),
];
const LESS: &[(&str, &str)] = &[
    (
        "bootstrap-grid",
        include_str!("../fixtures/css/bootstrap-grid.less"),
    ),
    (
        "ant-design-button",
        include_str!("../fixtures/css/ant-design-button.less"),
    ),
    (
        "semantic-ui-dropdown",
        include_str!("../fixtures/css/semantic-ui-dropdown.less"),
    ),
];

fn bench_documents(c: &mut Criterion) {
    let consume_event = |event| {
        black_box(event);
    };
    for (language, dialect, documents) in [
        ("css", Dialect::Css, CSS),
        ("scss", Dialect::Scss, SCSS),
        ("less", Dialect::Less, LESS),
    ] {
        let mut options = css::FormatOptions::default();
        options.syntax.dialect = dialect;
        for &(name, source) in documents {
            c.bench_function(&format!("{name}/{language}/parse/{ARCH}"), |b| {
                b.iter(|| {
                    parse(
                        black_box(source),
                        ParseOptions { dialect },
                        events(consume_event),
                    )
                })
            });
            c.bench_function(&format!("{name}/{language}/format/{ARCH}"), |b| {
                b.iter_with_large_drop(|| css::format(black_box(source), options).unwrap())
            });
        }
    }
}

criterion_group!(benches, bench_documents);
criterion_main!(benches);
