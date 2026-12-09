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
use swc_next_ecma_ast::{Lang, SourceType};
use swc_next_ecma_minifier::{CompressOptions, DefineValue, MinifierOptions};

use super::{Case, MinifierCase, fixtures};
use crate::util::read_optional;

const SWC_MINIFIER_DIRS: &[&str] = &["fixture", "pass-1", "pass-default"];

/// SWC minifier fixtures. The reference output is SWC's `output.js`.
#[derive(Debug)]
pub struct SwcMinifierCase {
    path: PathBuf,
    name: String,
    input: String,
    expected: Option<String>,
    options: MinifierOptions,
    source_type: SourceType,
}

impl SwcMinifierCase {
    fn try_read() -> io::Result<Vec<Self>> {
        let root = fixtures().join("swc/crates/swc_ecma_minifier/tests");
        let mut cases = Vec::new();
        for directory in SWC_MINIFIER_DIRS {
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
                // Mangled names are specific to each minifier, so outputs of
                // mangled fixtures cannot be compared.
                let expected = if case_dir.join("mangle.json").try_exists()? {
                    None
                } else {
                    read_optional(&case_dir.join("output.js"))?
                };
                let source_type = if config.module {
                    SourceType::Module
                } else {
                    // SWC parses these fixtures as a module only when they
                    // contain module syntax.
                    SourceType::Unambiguous
                };
                let relative_path = case_dir.strip_prefix(&root).unwrap();
                cases.push(Self {
                    name: relative_path.to_string_lossy().replace('\\', "/"),
                    input: fs::read_to_string(&path)?,
                    expected,
                    options: minifier_options(config),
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
struct TestDefaults {
    #[serde(default)]
    defaults: bool,
}

/// Reads the nearest `config.json` within the suite, as SWC does.
fn read_config(suite_root: &Path, case_dir: &Path) -> io::Result<TerserCompressorOptions> {
    for dir in case_dir.ancestors() {
        if let Some(source) = read_optional(&dir.join("config.json"))? {
            let mut config: TerserCompressorOptions =
                serde_json::from_str(&source).map_err(io::Error::other)?;
            let test_defaults: TestDefaults =
                serde_json::from_str(&source).map_err(io::Error::other)?;
            // SWC's test runner overrides `defaults` to `false` when omitted.
            config.defaults = test_defaults.defaults;
            return Ok(config);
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
fn minifier_options(config: TerserCompressorOptions) -> MinifierOptions {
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

impl Case for SwcMinifierCase {
    const NAME: &'static str = "swc";

    fn read() -> Vec<Self> {
        Self::try_read().unwrap()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn code(&self) -> &str {
        &self.input
    }

    fn source_type(&self) -> SourceType {
        self.source_type
    }

    fn lang(&self) -> Lang {
        Lang::Js
    }

    fn expects_error(&self) -> bool {
        false
    }
}

impl MinifierCase for SwcMinifierCase {
    fn minifier_options(&self) -> MinifierOptions {
        self.options.clone()
    }

    fn expected_output(&self) -> Option<&str> {
        self.expected.as_deref()
    }
}
