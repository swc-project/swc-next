use std::{
    collections::HashMap,
    fs::read_to_string,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use jwalk::WalkDir;
use rayon::prelude::*;
use saphyr::{LoadableYamlNode, Yaml};
use swc_next_ecma_ast::{Lang, SourceType};
use swc_next_ecma_minifier::{CompressOptions, MangleOptions, MinifierOptions};

use crate::{
    cases::{Case, ExecMode, MinifierExecCase, fixtures},
    util::crate_root,
};

/// https://github.com/evanw/esbuild/blob/main/scripts/test262.js
pub struct Test262Case {
    path: PathBuf,
    code: String,
    source_type: SourceType,
    expected: ExpectedOutcome,
    includes: Vec<String>,
    is_async: bool,
    raw: bool,
    name: &'static str,
}

#[derive(Debug, Clone)]
enum ExpectedOutcome {
    Pass,
    SyntaxError,
    ResolutionError,
    RuntimeError(Option<String>),
}

#[derive(Debug, Default)]
struct Meta {
    negative: Option<MetaNegative>,
    includes: Vec<String>,
    module: bool,
    only_strict: bool,
    no_strict: bool,
    raw: bool,
    is_async: bool,
}

#[derive(Debug)]
struct MetaNegative {
    phase: Phase,
    error_type: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
enum Phase {
    Parse,
    Early,
    Resolution,
    Runtime,
}

impl From<&str> for Phase {
    fn from(value: &str) -> Self {
        match value {
            "parse" => Self::Parse,
            "early" => Self::Early,
            "resolution" => Self::Resolution,
            "runtime" => Self::Runtime,
            _ => panic!("invalid meta phase"),
        }
    }
}

fn harness_files() -> &'static HashMap<String, String> {
    static HARNESS: OnceLock<HashMap<String, String>> = OnceLock::new();
    HARNESS.get_or_init(|| {
        let dir = fixtures().join("test262/harness");
        let mut map = HashMap::new();
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) == Some("js")
                    && let Some(name) = path.file_name().and_then(|s| s.to_str())
                    && let Ok(content) = read_to_string(&path)
                {
                    map.insert(name.to_owned(), content);
                }
            }
        }
        map
    })
}

impl Test262Case {
    fn read_cases() -> Vec<Self> {
        let roots = [
            fixtures().join("test262/test"),
            crate_root().join("fixtures-test262-legacy"),
        ];
        roots
            .into_iter()
            .flat_map(WalkDir::new)
            .filter_map(|file| {
                let file = file.unwrap();
                if !file.file_type().is_file() {
                    return None;
                }

                let path = file.path();
                let normalized_path = path.to_string_lossy().replace('\\', "/");
                // These Annex B cases require call expressions to be accepted as assignment
                // targets in non-strict mode, which this parser intentionally does not support.
                (normalized_path.ends_with(".js")
                    && !normalized_path.contains("_FIXTURE")
                    && !normalized_path.contains("test262/test/staging")
                    && !normalized_path
                        .contains("test262/test/annexB/language/expressions/assignmenttargettype"))
                .then_some(path)
            })
            .collect::<Vec<_>>()
            .into_par_iter()
            .flat_map(Self::read_file)
            .collect()
    }

    pub(super) fn read_file(path: PathBuf) -> Vec<Self> {
        let code = read_to_string(&path).unwrap();
        let Some(meta) = parse_meta(&code) else {
            return Vec::new();
        };
        let expected = match meta.negative {
            None => ExpectedOutcome::Pass,
            Some(MetaNegative {
                phase: Phase::Parse | Phase::Early,
                ..
            }) => ExpectedOutcome::SyntaxError,
            Some(MetaNegative {
                phase: Phase::Resolution,
                ..
            }) => ExpectedOutcome::ResolutionError,
            Some(MetaNegative {
                phase: Phase::Runtime,
                error_type,
            }) => ExpectedOutcome::RuntimeError(error_type),
        };

        if meta.module {
            return vec![Self {
                path,
                code,
                source_type: SourceType::Module,
                expected,
                includes: meta.includes,
                is_async: meta.is_async,
                raw: meta.raw,
                name: "module",
            }];
        }

        let mut cases = Vec::with_capacity(2);
        if !meta.only_strict {
            cases.push(Self {
                path: path.clone(),
                code: code.clone(),
                source_type: SourceType::Script,
                expected: expected.clone(),
                includes: meta.includes.clone(),
                is_async: meta.is_async,
                raw: meta.raw,
                name: "sloppy",
            });
        }
        if !meta.no_strict && !meta.raw {
            cases.push(Self {
                path,
                code: format!("\"use strict\";\n{code}"),
                source_type: SourceType::Script,
                expected,
                includes: meta.includes,
                is_async: meta.is_async,
                raw: meta.raw,
                name: "strict",
            });
        }
        cases
    }
}

fn parse_meta(source: &str) -> Option<Meta> {
    let meta_start = source.find("/*---")?;
    let meta_end = source.find("---*/")?;
    let meta_str = &source[meta_start + 5..meta_end];

    let yaml = Yaml::load_from_str(meta_str).unwrap_or_default();
    let Some(yaml) = yaml.first() else {
        return Some(Meta::default());
    };

    let flags = yaml
        .as_mapping_get("flags")
        .and_then(Yaml::as_sequence)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let has_flag = |expected| flags.iter().any(|flag| flag.as_str() == Some(expected));

    let includes = yaml
        .as_mapping_get("includes")
        .and_then(Yaml::as_sequence)
        .map(|seq| {
            seq.iter()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();

    Some(Meta {
        negative: yaml
            .as_mapping_get("negative")
            .filter(|yaml| !yaml.is_null() && !yaml.is_badvalue())
            .map(|yaml| {
                if yaml.as_str() == Some("SyntaxError") {
                    return MetaNegative {
                        phase: Phase::Parse,
                        error_type: Some("SyntaxError".into()),
                    };
                }

                MetaNegative {
                    phase: yaml
                        .as_mapping_get("phase")
                        .map(|p| Phase::from(p.as_str().unwrap()))
                        .unwrap_or(Phase::Parse),
                    error_type: yaml
                        .as_mapping_get("type")
                        .and_then(Yaml::as_str)
                        .map(str::to_owned),
                }
            }),
        includes,
        module: has_flag("module"),
        only_strict: has_flag("onlyStrict"),
        no_strict: has_flag("noStrict"),
        raw: has_flag("raw"),
        is_async: has_flag("async"),
    })
}

impl Case for Test262Case {
    const NAME: &'static str = "test262";

    fn read() -> Vec<Self> {
        Self::read_cases()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn name(&self) -> &str {
        self.name
    }

    fn code(&self) -> &str {
        &self.code
    }

    fn source_type(&self) -> SourceType {
        self.source_type
    }

    fn lang(&self) -> Lang {
        Lang::Js
    }

    fn expects_error(&self) -> bool {
        matches!(self.expected, ExpectedOutcome::SyntaxError)
    }
}

impl Test262Case {
    fn is_runtime_eligible(&self) -> bool {
        matches!(
            self.expected,
            ExpectedOutcome::Pass | ExpectedOutcome::RuntimeError(_)
        )
    }

    fn runtime_prelude(&self) -> Option<String> {
        if self.raw {
            return None;
        }
        let harness = harness_files();
        let mut prelude = String::new();
        for name in ["assert.js", "sta.js"] {
            if let Some(content) = harness.get(name) {
                prelude.push_str(content);
                prelude.push('\n');
            }
        }
        if self.is_async
            && let Some(content) = harness.get("doneprintHandle.js")
        {
            prelude.push_str(content);
            prelude.push('\n');
        }
        for name in &self.includes {
            if let Some(content) = harness.get(name) {
                prelude.push_str(content);
                prelude.push('\n');
            }
        }
        Some(prelude)
    }
}

/// Test262 path substrings skipped by `minifier_exec`.
const IGNORE: &[&str] = &[
    // `Function.prototype.toString()` tests assert exact comments and
    // whitespace from the original source, which minification intentionally
    // removes.
    "built-ins/Function/prototype/toString/",
    // QuickJS-NG bug: `{ [key]: () => {} }` evaluates `ToPropertyKey(key)`
    // twice (once for setting the arrow function name and once for defining
    // the property), whereas ECMAScript 13.2.5.5 evaluates it once.
    "language/computed-property-names/to-name-side-effects/object.js",
    // Parser/AST limitation (tracked in `estree_test262.snap`):
    // `SimpleAssignmentTarget` does not preserve parentheses around `(fn)`
    // in `(fn) = function() {}`, so `parse -> codegen` drops them before
    // minification even runs.
    "language/expressions/assignment/fn-name-lhs-cover.js",
];

impl MinifierExecCase for Test262Case {
    fn minifier_options(&self) -> MinifierOptions {
        MinifierOptions {
            compress: Some(CompressOptions {
                keep_class_names: true,
                keep_fn_names: true,
                ..CompressOptions::default()
            }),
            mangle: Some(MangleOptions {
                keep_class_names: true,
                keep_fn_names: true,
                ..MangleOptions::default()
            }),
        }
    }

    fn exec_mode(&self) -> Option<ExecMode> {
        if !self.is_runtime_eligible() {
            return None;
        }
        let path = self.path().to_string_lossy().replace('\\', "/");
        if IGNORE.iter().any(|pattern| path.contains(pattern)) {
            return None;
        }
        Some(ExecMode::Test262)
    }

    fn exec_prelude(&self) -> Option<String> {
        self.runtime_prelude()
    }

    fn expected_runtime_error(&self) -> Option<&str> {
        match &self.expected {
            ExpectedOutcome::RuntimeError(error_type) => error_type.as_deref(),
            _ => None,
        }
    }

    fn is_async(&self) -> bool {
        self.is_async
    }
}
