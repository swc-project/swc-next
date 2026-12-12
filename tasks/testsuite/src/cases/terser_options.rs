use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;
use swc_core::ecma::minifier::option::terser::{
    TerserCompressorOptions, TerserInlineOption, TerserSequenceOptions, TerserTopLevelOptions,
};
use swc_next_ecma_minifier::{CompressOptions, DefineValue, MangleOptions, MinifierOptions};

#[derive(Deserialize)]
#[serde(untagged)]
enum MangleConfigFile {
    Bool(bool),
    Object(MangleConfigObject),
}

#[derive(Default, Deserialize)]
struct MangleConfigObject {
    #[serde(default)]
    keep_classnames: bool,
    #[serde(default)]
    keep_fnames: bool,
    #[serde(default)]
    reserved: Vec<String>,
    #[serde(default)]
    toplevel: bool,
}

pub(super) fn parse_mangle_value(value: Value) -> Option<MangleOptions> {
    let Ok(config) = serde_json::from_value::<MangleConfigFile>(value) else {
        return Some(MangleOptions::default());
    };
    match config {
        MangleConfigFile::Bool(false) => None,
        MangleConfigFile::Bool(true) => Some(MangleOptions::default()),
        MangleConfigFile::Object(obj) => Some(MangleOptions {
            keep_class_names: obj.keep_classnames,
            keep_fn_names: obj.keep_fnames,
            props: None,
            reserved: obj.reserved,
            top_level: obj.toplevel,
            ..MangleOptions::default()
        }),
    }
}

pub(super) fn parse_config_value(value: Value) -> TerserCompressorOptions {
    let defaults = value
        .as_object()
        .and_then(|obj| obj.get("defaults"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let Ok(mut config) = serde_json::from_value::<TerserCompressorOptions>(value) else {
        return TerserCompressorOptions {
            defaults: false,
            ..TerserCompressorOptions::default()
        };
    };
    config.defaults = defaults;
    config
}

/// Maps Terser/SWC compress options to this minifier's options.
pub(super) fn minifier_options(config: TerserCompressorOptions) -> MinifierOptions {
    let defaults = config.defaults;
    let unused = config.unused.unwrap_or(defaults);
    let reduce_vars = config.reduce_vars.unwrap_or(defaults);
    let expression = config.expression;

    MinifierOptions {
        compress: Some(CompressOptions {
            target: CompressOptions::default().target,
            arrows: config.arrows.unwrap_or(defaults),
            blocks: true,
            booleans: config.booleans.unwrap_or(defaults),
            collapse_vars: config.collapse_vars.unwrap_or(defaults),
            comparisons: config.comparisons.unwrap_or(defaults),
            conditionals: config.conditionals.unwrap_or(defaults) && !expression,
            const_to_let: config.const_to_let.unwrap_or(defaults),
            dead_code: config.dead_code.unwrap_or(defaults),
            defines: defines(config.global_defs),
            directives: config.directives.unwrap_or(defaults),
            drop_console: config.drop_console,
            drop_debugger: config.drop_debugger.unwrap_or(defaults),
            evaluate: config.evaluate.unwrap_or(defaults),
            global_defs: !config.ie8,
            hoist_funs: config.hoist_funs,
            hoist_vars: config.hoist_vars,
            if_return: config.if_return.unwrap_or(defaults),
            iife_params: unused || reduce_vars,
            inline: config.inline.map_or(defaults, |inline| match inline {
                TerserInlineOption::Bool(value) => value,
                TerserInlineOption::Num(value) => value > 0,
            }),
            join_vars: config.join_vars.unwrap_or(defaults),
            keep_class_names: config.keep_classnames,
            keep_fargs: config.keep_fargs,
            keep_fn_names: config.keep_fnames,
            loops: config.loops.unwrap_or(defaults) && !expression,
            negate_iife: config.negate_iife.unwrap_or(defaults) && !expression,
            pristine_globals: config.unsafe_passes || config.pristine_globals == Some(true),
            properties: config.properties.unwrap_or(defaults),
            pure_funcs: config.pure_funcs,
            reduce_funcs: reduce_vars && unused,
            reduce_vars,
            sequences: config
                .sequences
                .map_or(defaults, |sequences| match sequences {
                    TerserSequenceOptions::Bool(value) => value,
                    TerserSequenceOptions::Num(value) => value > 0,
                }),
            side_effects: config.side_effects.unwrap_or(defaults),
            typeofs: config.typeofs.unwrap_or(defaults),
            top_level: matches!(config.toplevel, Some(TerserTopLevelOptions::Bool(true)))
                || config.module,
            unused,
        }),
        mangle: None,
    }
}

/// SWC's `global_defs` entries whose values are primitive constants.
/// Entries that define code, written with an `@` prefix, are skipped.
fn defines<K: AsRef<str>>(
    entries: impl IntoIterator<Item = (K, Value)>,
) -> BTreeMap<String, DefineValue> {
    entries
        .into_iter()
        .filter(|(key, _)| !key.as_ref().starts_with('@'))
        .filter_map(|(key, value)| {
            let value = match value {
                Value::Null => DefineValue::Null,
                Value::Bool(value) => DefineValue::Boolean(value),
                Value::Number(value) => DefineValue::Number(value.as_f64()?),
                Value::String(value) => DefineValue::String(value),
                _ => return None,
            };
            Some((key.as_ref().to_owned(), value))
        })
        .collect()
}

/// Attaches mangle options to `options`, pairing `keep_fn_names` and
/// `keep_class_names` into `compress` to match Terser and SWC semantics where
/// mangle name preservation also prevents compression from dropping names.
pub(super) fn with_mangle(
    mut options: MinifierOptions,
    mangle: Option<MangleOptions>,
) -> MinifierOptions {
    if let (Some(compress), Some(mangle)) = (&mut options.compress, &mangle) {
        compress.keep_fn_names |= mangle.keep_fn_names;
        compress.keep_class_names |= mangle.keep_class_names;
    }
    options.mangle = mangle;
    options
}

pub(super) fn has_purity_annotation(source: &str) -> bool {
    source.contains("#__PURE__")
        || source.contains("@__PURE__")
        || source.contains("#__NO_SIDE_EFFECTS__")
        || source.contains("@__NO_SIDE_EFFECTS__")
}
