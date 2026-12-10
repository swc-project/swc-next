pub mod swc_minifier;
pub mod terser_exec;
pub mod test262_exec;

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use jwalk::WalkDir;
use serde::Deserialize;
use serde_json::Value;
use swc_core::ecma::minifier::option::terser::{
    TerserCompressorOptions, TerserInlineOption, TerserSequenceOptions, TerserTopLevelOptions,
};
use swc_next_ecma_ast::SourceType;
use swc_next_ecma_minifier::{CompressOptions, DefineValue, MangleOptions, MinifierOptions};

pub use swc_minifier::SwcMinifierCase;
pub use terser_exec::TerserMinifierCase;

use super::fixtures;
use crate::util::read_optional;

/// Fixture root of SWC's minifier tests, including its terser port.
pub(super) fn minifier_fixtures() -> PathBuf {
    fixtures().join("swc/crates/swc_ecma_minifier/tests")
}

#[derive(Debug)]
pub(super) struct MinifierFixture {
    pub(super) path: PathBuf,
    pub(super) name: String,
    pub(super) input: String,
    pub(super) expected: Option<String>,
    pub(super) options: MinifierOptions,
    pub(super) runtime_options: MinifierOptions,
    pub(super) skip_runtime: bool,
    pub(super) has_expected_stdout: bool,
    pub(super) has_repeat_stdout: bool,
    pub(super) source_type: SourceType,
}

impl MinifierFixture {
    pub(super) fn read_all(directories: &[&str], reference: &str) -> io::Result<Vec<Self>> {
        let root = minifier_fixtures();
        let mut cases = Vec::new();
        for directory in directories {
            let suite_root = root.join(directory);
            // The walk skips dot-prefixed directories, which SWC uses to
            // disable fixtures.
            for entry in WalkDir::new(&suite_root) {
                let entry = entry.map_err(io::Error::other)?;
                if !entry.file_type().is_file() || entry.file_name() != "input.js" {
                    continue;
                }

                let path = entry.path();
                let case_dir = path.parent().unwrap();
                let config = read_config(&suite_root, case_dir)?;
                let mangle_path = case_dir.join("mangle.json");
                let has_mangle_file = mangle_path.try_exists()?;
                // Mangled names are specific to each minifier, so outputs of
                // mangled fixtures cannot be compared textually.
                let expected = if has_mangle_file {
                    None
                } else {
                    read_optional(&case_dir.join(reference))?
                };
                let source_type = if config.module {
                    SourceType::Module
                } else {
                    // SWC parses these fixtures as a module only when they
                    // contain module syntax.
                    SourceType::Unambiguous
                };
                let input = fs::read_to_string(&path)?;
                let skip_runtime =
                    config.ie8 || config.drop_console || input.contains("/*#/PURE/*/");
                let mangle = if has_mangle_file {
                    read_mangle(&mangle_path)?
                } else {
                    None
                };
                let options = minifier_options(config);
                let runtime_options = MinifierOptions {
                    mangle,
                    ..options.clone()
                };
                let has_expected_stdout = case_dir.join("expected.stdout").try_exists()?;
                let has_repeat_stdout = case_dir.join("expected.repeat-stdout").try_exists()?;
                let relative_path = case_dir.strip_prefix(&root).unwrap();
                cases.push(Self {
                    name: relative_path.to_string_lossy().replace('\\', "/"),
                    input,
                    expected,
                    options,
                    runtime_options,
                    skip_runtime,
                    has_expected_stdout,
                    has_repeat_stdout,
                    source_type,
                    path,
                });
            }
        }

        cases.sort_unstable_by(|left, right| left.path.cmp(&right.path));
        Ok(cases)
    }
}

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
        }),
    }
}

fn read_mangle(path: &Path) -> io::Result<Option<MangleOptions>> {
    let Some(source) = read_optional(path)? else {
        return Ok(None);
    };
    let Ok(value) = serde_json::from_str::<Value>(&source) else {
        return Ok(Some(MangleOptions::default()));
    };
    Ok(parse_mangle_value(value))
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

/// Reads the nearest `config.json` within the suite, as SWC does.
fn read_config(suite_root: &Path, case_dir: &Path) -> io::Result<TerserCompressorOptions> {
    for dir in case_dir.ancestors() {
        if let Some(source) = read_optional(&dir.join("config.json"))? {
            let Ok(value) = serde_json::from_str::<Value>(&source) else {
                return Ok(TerserCompressorOptions {
                    defaults: false,
                    ..TerserCompressorOptions::default()
                });
            };
            return Ok(parse_config_value(value));
        }
        if dir == suite_root {
            break;
        }
    }
    Ok(TerserCompressorOptions {
        defaults: false,
        ..TerserCompressorOptions::default()
    })
}

/// Maps SWC's compress options to this minifier's options.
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
