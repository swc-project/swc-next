use std::path::Path;

use swc_next_ecma_ast::{Lang, SourceType};

pub mod options;
pub mod parser;
pub mod transform;

pub use parser::BabelParserCase;
pub use transform::BabelTransformCase;

use options::BabelOptions;

const INPUT_FILE_NAMES: &[&str] = &[
    "input.js",
    "input.jsx",
    "input.mjs",
    "input.cjs",
    "input.ts",
    "input.tsx",
    "input.mts",
    "input.cts",
    "input.d.ts",
];

fn source_type(path: &Path, options: &BabelOptions) -> SourceType {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("mjs" | "mts") => return SourceType::Module,
        Some("cjs" | "cts") => return SourceType::CommonJs,
        _ => {}
    }

    match options.source_type.as_deref() {
        Some("script") => SourceType::Script,
        Some("commonjs") => SourceType::CommonJs,
        Some("module") => SourceType::Module,
        Some("unambiguous") => SourceType::Unambiguous,
        // Babel's transform fixture harness treats plain files as scripts while
        // still accepting module syntax. `Unambiguous` is the closest match in
        // swc-next's mutually exclusive source-type model.
        None => SourceType::Unambiguous,
        Some(_) => SourceType::Module,
    }
}

fn lang(path: &Path, options: &BabelOptions) -> Lang {
    let path_lang = Lang::from_path(&path.to_string_lossy());
    if path_lang == Lang::Dts || options.is_typescript_definition() {
        return Lang::Dts;
    }

    let typescript = matches!(path_lang, Lang::Ts | Lang::Tsx)
        || options.is_typescript()
        || options.plugins.typescript.is_some();
    let jsx = matches!(path_lang, Lang::Jsx | Lang::Tsx) || options.is_jsx();
    match (typescript, jsx) {
        (true, true) => Lang::Tsx,
        (true, false) => Lang::Ts,
        (false, true) => Lang::Jsx,
        (false, false) => Lang::Js,
    }
}
