//! Storage of reduced findings, grouped into buckets.
//!
//! A bucket is the finding kind, the source type, and the options that the
//! failure needs (or the panic location). Inside a bucket, each case has a
//! shape hash of the reduced input, so similar inputs share one directory:
//!
//! ```text
//! <out>/<bucket>/<shape>/input.js      reduced input
//!                        options.json  fixture options
//!                        output.js     minified reduced input
//!                        finding.json  kind, behaviors, origin, hit count
//!                        original.js   input before reduction
//! <out>/<bucket>/hits                  findings in the bucket, also skipped ones
//! <out>/known.txt                      buckets to skip, one per line
//! ```

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use swc_next_ecma_ast::SourceType;

use crate::{config::fixture_options, oracle::Finding};

/// Metadata of a stored case.
#[derive(Serialize, Deserialize)]
pub struct CaseReport {
    pub bucket: String,
    /// Options that the failure needs.
    pub active_options: Vec<String>,
    /// Generator seed or input file of the first program that failed.
    pub origin: String,
    pub hits: u64,
    pub first_seen: u64,
    pub finding: Finding,
}

pub struct Store {
    root: PathBuf,
    known: HashSet<String>,
    max_shapes: usize,
    lock: Mutex<()>,
}

/// What [`Store::record`] did with a finding.
pub enum Recorded {
    /// The bucket is listed in `known.txt`.
    Known,
    /// The bucket already has the maximum number of cases.
    Full,
    /// A case with the same shape exists.
    Duplicate,
    New(PathBuf),
}

impl Store {
    pub fn open(root: &Path, max_shapes: usize) -> Result<Self> {
        fs::create_dir_all(root).with_context(|| format!("create {}", root.display()))?;
        let known = match fs::read_to_string(root.join("known.txt")) {
            Ok(text) => text
                .lines()
                .filter_map(|line| line.split('#').next())
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_owned)
                .collect(),
            Err(_) => HashSet::new(),
        };
        Ok(Self {
            root: root.to_owned(),
            known,
            max_shapes,
            lock: Mutex::new(()),
        })
    }

    /// Returns why the bucket needs no new case, and counts the hit, so that
    /// the caller can skip the reduction. Returns `None` otherwise.
    pub fn skip_bucket(&self, bucket: &str) -> Option<Recorded> {
        let _guard = self.lock.lock().unwrap();
        let directory = self.root.join(bucket);
        if self.known.contains(bucket) {
            bump(&directory.join("hits"));
            return Some(Recorded::Known);
        }
        if count_cases(&directory) >= self.max_shapes {
            bump(&directory.join("hits"));
            return Some(Recorded::Full);
        }
        None
    }

    /// Stores a reduced case unless a case with the same shape exists or the
    /// bucket is full.
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &self,
        bucket: &str,
        active_options: Vec<String>,
        source_type: SourceType,
        minify: &Value,
        reduced: &str,
        original: &str,
        origin: String,
        finding: Finding,
    ) -> Result<Recorded> {
        let _guard = self.lock.lock().unwrap();
        let bucket_dir = self.root.join(bucket);
        bump(&bucket_dir.join("hits"));
        let directory = bucket_dir.join(shape_hash(reduced));
        let report_path = directory.join("finding.json");
        if let Ok(text) = fs::read_to_string(&report_path) {
            let mut report: CaseReport = serde_json::from_str(&text)?;
            report.hits += 1;
            fs::write(&report_path, serde_json::to_string_pretty(&report)?)?;
            return Ok(Recorded::Duplicate);
        }
        // Another thread can fill the bucket during the reduction.
        if count_cases(&bucket_dir) >= self.max_shapes {
            return Ok(Recorded::Full);
        }

        fs::create_dir_all(&directory)?;
        let options = fixture_options(source_type, minify);
        fs::write(directory.join("input.js"), reduced)?;
        fs::write(
            directory.join("options.json"),
            serde_json::to_string_pretty(&options)? + "\n",
        )?;
        fs::write(directory.join("original.js"), original)?;
        if let Finding::Mismatch { output, .. }
        | Finding::Unstable { output, .. }
        | Finding::InvalidOutput { output, .. } = &finding
        {
            fs::write(directory.join("output.js"), format!("{output}\n"))?;
        }
        let report = CaseReport {
            bucket: bucket.to_owned(),
            active_options,
            origin,
            hits: 1,
            first_seen: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |time| time.as_secs()),
            finding,
        };
        fs::write(&report_path, serde_json::to_string_pretty(&report)?)?;
        Ok(Recorded::New(directory))
    }
}

fn count_cases(directory: &Path) -> usize {
    fs::read_dir(directory).map_or(0, |entries| {
        entries
            .filter_map(Result::ok)
            .filter(|entry| entry.path().is_dir())
            .count()
    })
}

fn bump(path: &Path) {
    let count: u64 = fs::read_to_string(path)
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, format!("{}\n", count + 1));
}

/// Bucket name for a finding.
pub fn bucket_name(finding: &Finding, source_type: SourceType, active: &[String]) -> String {
    if let Finding::Panic { message } = finding {
        // The location identifies the panic; the message can contain values.
        let location = message.rsplit(" at ").next().unwrap_or(message);
        return format!("panic-{}", sanitize(location));
    }
    let source_type = match source_type {
        SourceType::Module => "module",
        _ => "script",
    };
    if let Finding::InvalidOutput { error, .. } = finding {
        // The error identifies invalid output better than the options: a
        // printer defect shows up with many option sets.
        return format!(
            "invalid_output-{source_type}-{}",
            sanitize(&error_signature(error))
        );
    }
    let options = if active.is_empty() {
        "none".to_owned()
    } else {
        active.join("+")
    };
    format!("{}-{source_type}-{}", finding.kind(), sanitize(&options))
}

/// The error message without quoted names, at most 60 characters long.
pub fn error_signature(error: &str) -> String {
    let mut signature = String::new();
    let mut quote = None;
    for c in error.chars() {
        match quote {
            Some(open) if c == open => quote = None,
            Some(_) => {}
            None if matches!(c, '\'' | '"' | '`') => quote = Some(c),
            None => signature.push(c),
        }
    }
    signature
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("_")
        .chars()
        .take(60)
        .collect()
}

fn sanitize(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

const KEYWORDS: &[&str] = &[
    "async",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "default",
    "delete",
    "do",
    "else",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "get",
    "if",
    "in",
    "instanceof",
    "let",
    "new",
    "null",
    "of",
    "return",
    "set",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "undefined",
    "var",
    "void",
    "while",
    "yield",
];

/// Hash of the token sequence with identifiers, numbers, and strings
/// replaced by placeholders. Inputs that differ only in names or literal
/// values have the same shape.
pub fn shape_hash(source: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |text: &str| {
        for byte in text.bytes().chain([0]) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    };
    let chars: Vec<char> = source.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        let c = chars[index];
        if c.is_whitespace() {
            index += 1;
        } else if c.is_alphabetic() || c == '_' || c == '$' || c == '#' {
            let start = index;
            while index < chars.len()
                && (chars[index].is_alphanumeric() || chars[index] == '_' || chars[index] == '$')
            {
                index += 1;
            }
            index = index.max(start + 1);
            let word: String = chars[start..index].iter().collect();
            feed(if KEYWORDS.contains(&word.as_str()) {
                &word
            } else {
                "a"
            });
        } else if c.is_ascii_digit() {
            while index < chars.len() && (chars[index].is_alphanumeric() || chars[index] == '.') {
                index += 1;
            }
            feed("0");
        } else if matches!(c, '"' | '\'' | '`') {
            index += 1;
            while index < chars.len() && chars[index] != c {
                if chars[index] == '\\' {
                    index += 1;
                }
                index += 1;
            }
            index += 1;
            feed("s");
        } else {
            let mut buffer = [0; 4];
            feed(c.encode_utf8(&mut buffer));
            index += 1;
        }
    }
    format!("{:016x}", hash)
}

#[cfg(test)]
mod tests {
    use swc_next_ecma_ast::SourceType;

    use super::{bucket_name, shape_hash};
    use crate::oracle::Finding;

    #[test]
    fn buckets() {
        let finding = Finding::InvalidOutput {
            error: "V8: Identifier 'a' has already been declared".to_owned(),
            output: String::new(),
        };
        let bucket = bucket_name(&finding, SourceType::Script, &["mangle".to_owned()]);
        assert_eq!(
            bucket,
            "invalid_output-script-V8__Identifier_has_already_been_declared"
        );
    }

    #[test]
    fn shapes() {
        assert_eq!(shape_hash("var a = 1;"), shape_hash("var bb = 22 ;"));
        assert_eq!(shape_hash("f('x')"), shape_hash("g(\"y\")"));
        assert_ne!(shape_hash("var a = 1;"), shape_hash("let a = 1;"));
        assert_ne!(shape_hash("a + b"), shape_hash("a - b"));
    }
}
