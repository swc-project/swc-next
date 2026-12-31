use std::{
    fs,
    path::{Path, PathBuf},
};

use jwalk::WalkDir;
use serde::Deserialize;

pub const NAME: &str = "ecma_exec";

pub fn pinned_root() -> PathBuf {
    super::fixtures().join("ecma-exec-conformance")
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ClassFields {
    Define,
    Assign,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Variant {
    pub class_fields: ClassFields,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Metadata {
    pub sources: Vec<String>,
    topics: Vec<String>,
    features: Vec<String>,
    #[serde(default)]
    pub variants: Vec<Variant>,
}

impl Metadata {
    fn read(path: &Path) -> Result<Self, String> {
        let json = fs::read(path).map_err(|error| error.to_string())?;
        let data: Self = serde_json::from_slice(&json).map_err(|error| error.to_string())?;
        if data.sources.is_empty() || data.sources.iter().any(|s| !s.starts_with("https://")) {
            return Err("expected full source URLs".into());
        }
        if data.topics.is_empty()
            || data.features.is_empty()
            || data
                .topics
                .iter()
                .chain(&data.features)
                .any(|tag| tag.is_empty())
        {
            return Err("expected non-empty topics and features".into());
        }
        Ok(data)
    }

    fn matches(&self, filter: &str) -> bool {
        self.topics
            .iter()
            .chain(&self.features)
            .chain(&self.sources)
            .any(|s| s.contains(filter))
    }
}

pub struct Case {
    pub path: PathBuf,
    pub name: String,
    pub metadata: Metadata,
}

#[derive(Default)]
pub struct Corpus {
    pub cases: Vec<Case>,
    pub deferred: usize,
}

pub fn discover(root: &Path, filter: &str) -> Result<Corpus, String> {
    let mut corpus = Corpus::default();
    let tests = root.join("tests");
    if !tests.is_dir() {
        return Err(format!(
            "missing {}. Run ./scripts/clone_fixtures.sh or provide a corpus path",
            tests.display()
        ));
    }
    for entry in WalkDir::new(tests) {
        let entry = entry.map_err(|error| error.to_string())?;
        if entry.file_type().is_dir() {
            continue;
        }
        let path = entry.path();
        if !entry.file_type().is_file() {
            return Err(format!("expected a regular file at {}", path.display()));
        }
        let name = path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        match path.extension().and_then(|s| s.to_str()) {
            Some("json") => {
                if !path.with_extension("").is_file() {
                    return Err(format!("orphan metadata {name}"));
                }
                continue;
            }
            Some("mjs" | "cjs") => {}
            Some("mjsx" | "cjsx" | "mts" | "cts" | "mtsx" | "ctsx") => {
                corpus.deferred += 1;
                continue;
            }
            _ => return Err(format!("unrecognized fixture {name}")),
        }
        let metadata = Metadata::read(&path.with_added_extension("json"))
            .map_err(|error| format!("{name}.json: {error}"))?;
        if name.contains(filter) || metadata.matches(filter) {
            corpus.cases.push(Case {
                path,
                name,
                metadata,
            });
        }
    }
    corpus.cases.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    if corpus.cases.is_empty() {
        return Err(format!(
            "no matching JavaScript fixtures in {}",
            root.display()
        ));
    }
    Ok(corpus)
}
