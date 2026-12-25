use std::{fs, path::Path};

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Lang, SourceType};
use swc_next_ecma_codegen::{Comments, Options as PrintOptions, generate};
use swc_next_ecma_parser::{NoTokenParserConfig, Options as ParserOptions, Parser};
use swc_next_ecma_react_compiler::{default_plugin_options, transform};

fn run_snapshots(subdir: &str, comments: bool) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(subdir);
    insta::glob!(&root, "**/*.{js,jsx,ts,tsx}", |path| {
        let source = fs::read_to_string(path).unwrap();
        let parser = ParserOptions {
            lang: Lang::from_path(path.to_str().unwrap()),
            source_type: SourceType::Unambiguous,
            ..Default::default()
        };
        let arena = Allocator::new();
        let mut ast = Parser::init(&arena, &source, parser, NoTokenParserConfig)
            .parse()
            .ast;
        transform(&mut ast, default_plugin_options()).unwrap();
        let code = generate(
            &ast,
            PrintOptions {
                comments: if comments {
                    Comments::all()
                } else {
                    Comments::none()
                },
                ..Default::default()
            },
        )
        .code;

        let directory = path.parent().unwrap();
        let name = path.file_name().unwrap().to_str().unwrap();
        let mut settings = insta::Settings::clone_current();
        settings.set_snapshot_path(directory);
        settings.set_prepend_module_to_snapshot(false);
        settings.set_omit_expression(true);
        settings.remove_snapshot_suffix();
        settings.remove_input_file();
        settings.bind(|| {
            insta::assert_snapshot!(name, code);
        });
    });
}

#[test]
fn swc() {
    run_snapshots("swc", false);
}

#[test]
fn fixtures() {
    run_snapshots("fixtures", true);
}
