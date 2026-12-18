mod support;

use std::path::Path;
use support::{Fixture, Kind, fixtures, parse, print};
use swc_next_allocator::Allocator;
use swc_next_ecma_react_compiler::{default_plugin_options, transform};

fn check(f: &Fixture, mode: &str) {
    let a = Allocator::new();
    let mut ctx = parse(&a, &f.source, f.parser, &f.path);
    let mut options = default_plugin_options();
    options.compilation_mode = mode.into();
    options.filename = Some(f.path.display().to_string());
    let result =
        transform(&mut ctx, options).unwrap_or_else(|e| panic!("{}: {e}", f.path.display()));
    match f.kind {
        Kind::Skip => {
            assert!(
                !result.changed && result.events.is_empty() && result.diagnostics.is_empty(),
                "{}",
                f.path.display()
            );
            return;
        }
        Kind::Build => return,
        Kind::Rename => assert!(
            result
                .diagnostics
                .iter()
                .any(|d| d.rule_id.as_deref() == Some("incompatible-library"))
        ),
        Kind::Compile => assert!(
            result.diagnostics.is_empty(),
            "{}: {:?}",
            f.path.display(),
            result.diagnostics
        ),
    }
    assert!(result.changed, "{}", f.path.display());
    let code = print(&ctx);
    // Compare decoded JSX text, not equivalent entity spellings.
    let mut parser = f.parser;
    parser.decode_jsx_html_entities = true;
    let normalized = |s: &str| print(&parse(&Allocator::new(), s, parser, &f.path));
    assert_eq!(
        normalized(&code),
        normalized(f.expected.as_ref().unwrap()),
        "{}",
        f.path.display()
    );
}

#[test]
fn upstream() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixture");
    for f in fixtures(&root) {
        check(&f, &f.mode);
        if f.kind == Kind::Skip {
            check(&f, "annotation");
        }
    }
}
