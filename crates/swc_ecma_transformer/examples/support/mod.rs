use std::{
    fs,
    path::{Path, PathBuf},
};

use clap::Parser;
use swc_next::js::{JsTransformApiOptions, transformer::transform_js_v2};
use swc_next_ecma_ast::Severity;

#[derive(Parser)]
#[command(about = "Run a transformer plug-in example and print the resulting code")]
struct Args {
    /// Use this source file in place of the plug-in's example.
    input: Option<PathBuf>,
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
}

pub fn run(input_name: &str) -> Result<(), String> {
    let args = Args::parse();
    let example = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples")
        .join(env!("CARGO_BIN_NAME"))
        .join(input_name);
    let config = example.with_file_name("options.json");
    let mut options: JsTransformApiOptions = serde_json::from_str(&read(&config)?)
        .map_err(|error| format!("{}: {error}", config.display()))?;
    let path = if let Some(input) = args.input {
        options.filename = Some(input.to_string_lossy().into_owned());
        input
    } else {
        options
            .filename
            .get_or_insert_with(|| input_name.to_owned());
        example
    };
    let input = read(&path)?;
    let output = transform_js_v2(&input, options);
    for diagnostic in &output.diagnostics {
        eprintln!(
            "{}:{}..{}: {}: {}",
            path.display(),
            diagnostic.span.start,
            diagnostic.span.end,
            diagnostic.severity.as_str(),
            diagnostic.message,
        );
    }
    if output
        .diagnostics
        .iter()
        .any(|d| d.severity == Severity::Error)
    {
        return Err(format!("Cannot transform '{}'", path.display()));
    }
    print!("{}", output.code);
    Ok(())
}
