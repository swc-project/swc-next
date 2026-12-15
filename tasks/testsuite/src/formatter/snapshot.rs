//! Prettier's Jest snapshots contain both file fixtures and inline snippets.
use std::{
    fs,
    path::{Path, PathBuf},
};

use super::{
    OptionSet, collect_test_dirs_recursive,
    range::{bound_literal, extract_markers},
    validate_fixture_version,
};
use crate::util::crate_root;

pub(super) fn snapshot_dirs(language: &str) -> Result<Vec<(String, PathBuf)>, String> {
    let suite = crate_root().join("fixtures/prettier");
    let root = suite.join("tests/format").join(language);
    let mut errors = Vec::new();
    validate_fixture_version(&suite, &mut errors);
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    let mut dirs = Vec::new();
    collect_test_dirs_recursive(&root, &mut dirs);
    if dirs.is_empty() {
        return Err(format!("no Prettier snapshots under {}", root.display()));
    }
    Ok(dirs
        .into_iter()
        .map(|dir| {
            let group = super::report_path(&dir, &root);
            (group, dir)
        })
        .collect())
}

pub(super) struct Snapshot<'a> {
    pub name: &'a str,
    pub parser: &'a str,
    pub options: OptionSet,
    input: &'a str,
    output: &'a str,
}

impl<'a> Snapshot<'a> {
    pub fn read(entry: &'a str) -> Option<Self> {
        let (name, body) = entry.split_once("`] = `\n")?;
        let (name, number) = name.rsplit_once(" format ")?;
        number.parse::<usize>().ok()?;
        let (header, body) = body.split_once(
            "\n=====================================input======================================\n",
        )?;
        let (input, body) = body.split_once(
            "\n=====================================output=====================================\n",
        )?;
        let (output, _) = body.rsplit_once(
            "\n================================================================================",
        )?;
        let mut parser = None;
        let mut options = OptionSet::new();
        for line in header.lines().skip(1) {
            let (key, value) = line.trim().split_once(": ")?;
            match key {
                // The first parser produces the reference output. Other parsers may
                // have separate error snapshots for the same input.
                "parsers" => {
                    let parsers: Vec<&str> = serde_json::from_str(value).ok()?;
                    parser = parsers.first().copied();
                }
                "printWidth" => {
                    let width = value.split_whitespace().next()?.parse::<u16>().ok()?;
                    options.insert(key.into(), width.into());
                }
                _ => {
                    let value =
                        bound_literal(key, value).or_else(|| serde_json::from_str(value).ok())?;
                    options.insert(key.into(), value);
                }
            }
        }
        Some(Self {
            name,
            parser: parser?,
            options,
            input,
            output,
        })
    }

    pub fn source(&self, dir: &Path, snippet: &str) -> Result<(String, PathBuf), String> {
        if self.name.starts_with("snippet: ") {
            return Ok((unescape_template(self.input), dir.join(snippet)));
        }
        let (name, _) = snapshot_key(self.name);
        let filepath = dir.join(name);
        let mut source = fs::read_to_string(&filepath)
            .map_err(|error| format!("{}: {error}", filepath.display()))?;
        // Physical inputs still contain the markers recorded as offsets in the snapshot.
        extract_markers(&mut source);
        Ok((source, filepath))
    }

    pub fn expected(&self) -> String {
        unescape_template(self.output)
    }
}

pub(super) fn snapshot_key(name: &str) -> (&str, &str) {
    match name.split_once(" - {") {
        Some((path, _)) => (path, &name[path.len() + " - ".len()..]),
        None => (name, ""),
    }
}

// Jest escapes backticks, backslashes and template interpolation in the snapshot file.
fn unescape_template(raw: &str) -> String {
    let mut source = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\'
            && let Some(escaped) = chars.next_if(|c| matches!(c, '\\' | '`' | '$'))
        {
            source.push(escaped);
        } else {
            source.push(ch);
        }
    }
    source
}
