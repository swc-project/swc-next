use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use jwalk::WalkDir;
use serde_json::{Map, Value};
use swc_next_ecma_ast::{Lang, SourceType};
use swc_next_ecma_minifier::{CompressOptions, DefineValue, MinifierOptions};

use super::{Case, MinifierCase, fixtures};
use crate::util::read_optional;

/// Fixture root of SWC's minifier tests, including its terser port.
fn minifier_fixtures() -> PathBuf {
    fixtures().join("swc/crates/swc_ecma_minifier/tests")
}

/// An `input.js` fixture of the SWC minifier tests.
#[derive(Debug)]
struct MinifierFixture {
    path: PathBuf,
    name: String,
    input: String,
    expected: Option<String>,
    options: MinifierOptions,
    source_type: SourceType,
}

impl MinifierFixture {
    /// Reads the fixtures in `directories`, which compare output with the
    /// `reference` file.
    fn read_all(directories: &[&str], reference: &str) -> io::Result<Vec<Self>> {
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
                // Mangled names are specific to each minifier, so outputs of
                // mangled fixtures cannot be compared. `drop_console` drops
                // the calls of every `console` method, so fixtures that list
                // the methods to drop cannot be compared either.
                let expected = if case_dir.join("mangle.json").try_exists()?
                    || config.get("drop_console").is_some_and(Value::is_array)
                {
                    None
                } else {
                    read_optional(&case_dir.join(reference))?
                };
                let relative_path = case_dir.strip_prefix(&root).unwrap();
                cases.push(Self {
                    name: relative_path.to_string_lossy().replace('\\', "/"),
                    input: fs::read_to_string(&path)?,
                    expected,
                    options: minifier_options(&config, reference == "output.terser.js"),
                    source_type: if config.get("module").and_then(Value::as_bool) == Some(true) {
                        SourceType::Module
                    } else {
                        // SWC parses these fixtures as a module only when they
                        // contain module syntax.
                        SourceType::Unambiguous
                    },
                    path,
                });
            }
        }

        cases.sort_unstable_by(|left, right| left.path.cmp(&right.path));
        Ok(cases)
    }
}

/// Reads the nearest `config.json` within the suite, as SWC does.
fn read_config(suite_root: &Path, case_dir: &Path) -> io::Result<Map<String, Value>> {
    for dir in case_dir.ancestors() {
        if let Some(config) = read_optional(&dir.join("config.json"))? {
            return serde_json::from_str(&config).map_err(io::Error::other);
        }
        if dir == suite_root {
            break;
        }
    }
    Ok(Map::new())
}

/// Maps terser compress options to this minifier's options.
///
/// As in the terser and SWC test runners, an option that the config omits
/// takes the value of `defaults`, which is `false` when omitted. Terser
/// shortens unshadowed global constants unless `ie8` is enabled.
///
/// `terser` selects terser's behavior where it differs from SWC's for the same
/// options.
fn minifier_options(config: &Map<String, Value>, terser: bool) -> MinifierOptions {
    let defaults = config.get("defaults").and_then(Value::as_bool) == Some(true);
    let option = |name| match config.get(name) {
        Some(Value::Bool(value)) => *value,
        // Non-boolean values select a variant of an enabled option.
        Some(_) => true,
        None => defaults,
    };
    // Terser keeps the completion value of a program minified as an
    // expression, which these rewrites change.
    let expression = config.get("expression").and_then(Value::as_bool) == Some(true);
    MinifierOptions {
        compress: Some(CompressOptions {
            target: CompressOptions::default().target,
            arrows: option("arrows"),
            // Terser removes empty statements and unneeded blocks without an
            // option.
            blocks: true,
            booleans: option("booleans"),
            collapse_vars: option("collapse_vars"),
            comparisons: option("comparisons"),
            conditionals: option("conditionals") && !expression,
            const_to_let: option("const_to_let"),
            dead_code: option("dead_code"),
            defines: defines(config.get("global_defs")),
            directives: option("directives"),
            // Terser and SWC disable `drop_console` even with `defaults`.
            drop_console: config.get("drop_console") == Some(&Value::Bool(true)),
            drop_debugger: option("drop_debugger"),
            evaluate: option("evaluate"),
            global_defs: config.get("ie8").and_then(Value::as_bool) != Some(true),
            hoist_funs: option("hoist_funs"),
            // `defaults` does not enable this option in terser or SWC.
            hoist_vars: config.get("hoist_vars").and_then(Value::as_bool) == Some(true),
            if_return: option("if_return"),
            // Terser removes the parameters of called function expressions
            // only through `keep_fargs`. SWC removes them with `unused` and
            // `reduce_vars`.
            iife_params: !terser && (option("unused") || option("reduce_vars")),
            inline: option("inline"),
            join_vars: option("join_vars"),
            // Terser and SWC keep names only on request.
            keep_class_names: config.get("keep_classnames") == Some(&Value::Bool(true)),
            // Terser keeps function arguments unless this is `false`.
            keep_fargs: config.get("keep_fargs").and_then(Value::as_bool) != Some(false),
            keep_fn_names: config.get("keep_fnames") == Some(&Value::Bool(true)),
            loops: option("loops") && !expression,
            negate_iife: option("negate_iife") && !expression,
            // Terser drops `new` from global constructors only with `unsafe`.
            pristine_globals: [config.get("unsafe"), config.get("pristine_globals")]
                .contains(&Some(&Value::Bool(true))),
            properties: option("properties"),
            pure_funcs: strings(config.get("pure_funcs")),
            // Terser moves single-use functions as part of `reduce_vars`
            // when `unused` is enabled; `defaults` does not enable it.
            reduce_funcs: option("reduce_vars") && option("unused"),
            reduce_vars: option("reduce_vars"),
            sequences: option("sequences"),
            side_effects: option("side_effects"),
            typeofs: option("typeofs"),
            // Terser's `module` implies `toplevel`. The variants `"funcs"` and
            // `"vars"` of `toplevel` optimize only some declarations.
            top_level: config.get("toplevel") == Some(&Value::Bool(true))
                || config.get("module") == Some(&Value::Bool(true)),
            unused: option("unused"),
        }),
        mangle: None,
    }
}

/// Terser's `global_defs` entries whose values are primitive constants.
/// Entries that define code, written with an `@` prefix, are skipped.
fn defines(value: Option<&Value>) -> BTreeMap<String, DefineValue> {
    let Some(Value::Object(entries)) = value else {
        return BTreeMap::new();
    };
    entries
        .iter()
        .filter(|(key, _)| !key.starts_with('@'))
        .filter_map(|(key, value)| {
            let value = match value {
                Value::Null => DefineValue::Null,
                Value::Bool(value) => DefineValue::Boolean(*value),
                Value::Number(value) => DefineValue::Number(value.as_f64()?),
                Value::String(value) => DefineValue::String(value.clone()),
                _ => return None,
            };
            Some((key.clone(), value))
        })
        .collect()
}

/// The strings of a JSON array, or nothing for another value.
fn strings(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|value| Some(value.as_str()?.to_owned()))
        .collect()
}

/// Terser compress tests, as ported to SWC's minifier test suite. The
/// reference output is terser's.
pub struct TerserMinifierCase(MinifierFixture);

/// SWC minifier fixtures. The reference output is SWC's.
pub struct SwcMinifierCase(MinifierFixture);

macro_rules! impl_minifier_case {
    ($case:ident, $name:literal, $directories:expr, $reference:literal) => {
        impl Case for $case {
            const NAME: &'static str = $name;

            fn read() -> Vec<Self> {
                let fixtures = MinifierFixture::read_all(&$directories, $reference).unwrap();
                fixtures.into_iter().map(Self).collect()
            }

            fn path(&self) -> &Path {
                &self.0.path
            }

            fn name(&self) -> &str {
                &self.0.name
            }

            fn code(&self) -> &str {
                &self.0.input
            }

            fn source_type(&self) -> SourceType {
                self.0.source_type
            }

            fn lang(&self) -> Lang {
                Lang::Js
            }

            fn expects_error(&self) -> bool {
                false
            }
        }

        impl MinifierCase for $case {
            fn minifier_options(&self) -> MinifierOptions {
                self.0.options.clone()
            }

            fn expected_output(&self) -> Option<&str> {
                self.0.expected.as_deref()
            }
        }
    };
}

impl_minifier_case!(
    TerserMinifierCase,
    "terser",
    ["terser/compress"],
    "output.terser.js"
);
impl_minifier_case!(
    SwcMinifierCase,
    "swc",
    ["fixture", "pass-1", "pass-default"],
    "output.js"
);
