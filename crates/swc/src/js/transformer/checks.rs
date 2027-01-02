//! Test entry points. Keep output failures separate from input diagnostics
//! so recovering fixture runners cannot accidentally skip a failed check.

use swc_next_ecma_ast::{Lang, SourceType};
use swc_next_ecma_parser::Options;

use super::{has_errors, v2};
use crate::{
    BoolOr,
    js::{JsOutput, JsTransformApiOptions},
};

pub fn transform_js_v2(source: &str, options: JsTransformApiOptions) -> Result<JsOutput, String> {
    let output = v2::transform_js(source, options.clone());
    check_output(&output, options)?;
    Ok(output)
}

pub fn check_output(output: &JsOutput, options: JsTransformApiOptions) -> Result<(), String> {
    let parser = options.parser.unwrap_or_default();
    let filename = options.filename.as_deref();
    let lang = parser
        .lang
        .map(Into::into)
        .or_else(|| filename.map(Lang::from_path))
        .unwrap_or_default();
    let source_type = parser
        .source_type
        .map(Into::into)
        .or_else(|| filename.map(SourceType::from_path))
        .unwrap_or_default();
    let parser = Options {
        lang,
        source_type,
        ..parser.into()
    };
    if has_errors(&output.diagnostics) {
        // Compile fixtures with expected diagnostics still require parseable output.
        return swc_next_ecma_transformer::check_output(&output.code, parser, &Default::default());
    }
    let mut config = options.transformer.unwrap_or_default();
    config
        .typescript
        .get_or_insert(BoolOr::Bool(lang.is_typescript()));
    config.jsx.get_or_insert(BoolOr::Bool(lang.is_jsx()));
    let transform = v2::to_options(config, options.filename)
        .map_err(|diagnostics| format!("invalid output check options: {diagnostics:?}"))?;
    swc_next_ecma_transformer::check_output(&output.code, parser, &transform)
}
