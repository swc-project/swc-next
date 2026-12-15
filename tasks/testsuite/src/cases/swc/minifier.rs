use std::{
    fs, io,
    path::{Path, PathBuf},
};

use jwalk::WalkDir;
use serde_json::Value;
use swc_core::ecma::minifier::option::terser::TerserCompressorOptions;
use swc_next_ecma_ast::{Lang, SourceType};
use swc_next_ecma_minifier::{MangleOptions, MinifierOptions};

use crate::{
    cases::{
        Case, ExecMode, MinifierExecCase, MinifierSnapshotCase, fixtures,
        terser_options::{
            has_purity_annotation, minifier_options, parse_config_value, parse_mangle_value,
        },
    },
    util::read_optional,
};

/// SWC minifier suites, as `(directory, snapshot)` pairs. The `exec` suite has
/// no reference output, so only the execution runner uses it.
const SWC_MINIFIER_DIRS: &[(&str, bool)] = &[
    ("exec", false),
    ("fixture", true),
    ("pass-1", true),
    ("pass-default", true),
];

/// SWC minifier fixtures. The reference output is SWC's `output.js`.
#[derive(Debug)]
pub struct SwcMinifierCase {
    path: PathBuf,
    name: String,
    input: String,
    expected: Option<String>,
    options: MinifierOptions,
    exec_options: MinifierOptions,
    exec_mode: Option<ExecMode>,
    expected_stdout: Option<String>,
    source_type: SourceType,
    /// Whether the minifier snapshot runner uses this case.
    snapshot: bool,
}

impl SwcMinifierCase {
    fn try_read() -> io::Result<Vec<Self>> {
        let root = fixtures().join("swc/crates/swc_ecma_minifier/tests");
        let mut cases = Vec::new();
        for &(directory, snapshot) in SWC_MINIFIER_DIRS {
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
                    read_optional(&case_dir.join("output.js"))?
                };
                let source_type = if config.module {
                    SourceType::Module
                } else {
                    // SWC parses these fixtures as a module only when they
                    // contain module syntax.
                    SourceType::Unambiguous
                };
                let input = fs::read_to_string(&path)?;
                let skip_exec = config.ie8 || config.drop_console || has_purity_annotation(&input);
                let mangle = if has_mangle_file {
                    read_mangle(&mangle_path)?
                } else {
                    None
                };
                let options = minifier_options(config);
                // In SWC fixtures, `mangle.keep_fnames` / `keep_classnames`
                // also prevents compression from dropping function/class names.
                let mut exec_options = options.clone();
                if let (Some(compress), Some(mangle)) = (&mut exec_options.compress, &mangle) {
                    compress.keep_fn_names |= mangle.keep_fn_names;
                    compress.keep_class_names |= mangle.keep_class_names;
                }
                exec_options.mangle = mangle;
                let (exec_mode, expected_stdout) = if skip_exec {
                    (None, None)
                } else if let Some(stdout) =
                    read_optional(&case_dir.join("expected.repeat-stdout"))?
                {
                    (Some(ExecMode::RepeatStdout), Some(stdout))
                } else if let Some(stdout) = read_optional(&case_dir.join("expected.stdout"))? {
                    (Some(ExecMode::Stdout), Some(stdout))
                } else {
                    (None, None)
                };
                let relative_path = case_dir.strip_prefix(&root).unwrap();
                cases.push(Self {
                    name: relative_path.to_string_lossy().replace('\\', "/"),
                    input,
                    expected,
                    options,
                    exec_options,
                    exec_mode,
                    expected_stdout,
                    source_type,
                    snapshot,
                    path,
                });
            }
        }

        cases.sort_unstable_by(|left, right| left.path.cmp(&right.path));
        Ok(cases)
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

impl MinifierSnapshotCase for SwcMinifierCase {
    fn minifier_options(&self) -> MinifierOptions {
        self.options.clone()
    }

    fn expected_output(&self) -> Option<&str> {
        self.expected.as_deref()
    }

    fn has_snapshot(&self) -> bool {
        self.snapshot
    }
}

impl MinifierExecCase for SwcMinifierCase {
    fn minifier_options(&self) -> MinifierOptions {
        self.exec_options.clone()
    }

    fn exec_mode(&self) -> Option<ExecMode> {
        self.exec_mode
    }

    fn expected_stdout(&self) -> Option<&str> {
        self.expected_stdout.as_deref()
    }
}
