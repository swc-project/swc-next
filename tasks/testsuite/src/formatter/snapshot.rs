//! Prettier's Jest snapshots contain both file fixtures and inline snippets.
use std::{
    collections::BTreeMap,
    env,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};

use super::{
    KNOWN_DIVERGENCES, OptionSet, PRETTIER_COMPATIBILITY_VERSION, PRETTIER_FIXTURE_REVISION,
    SNAPSHOT_DIR_NAME, SNAPSHOT_FILE_NAME, collect_test_dirs_recursive, print_text_diff,
    range::{bound_literal, extract_markers, strip_snapshot_gutter},
    replay::{Migration, Replay, Replays},
    validate_fixture_version,
};
use crate::util::crate_root;

mod css;
pub(super) mod stable;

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
    number: &'a str,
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
                    let width = match value.split_whitespace().next()? {
                        "Infinity" => u16::MAX,
                        value => value.parse::<u16>().ok()?,
                    };
                    options.insert(key.into(), width.into());
                }
                // A narrow ruler is printed below the actual option.
                "| printWidth" if options.contains_key("printWidth") => {}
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
            number,
            options,
            input,
            output,
        })
    }

    pub fn source(&self, dir: &Path, snippet: &str) -> Result<(String, PathBuf), String> {
        if self.name.starts_with("snippet: ") {
            return Ok((
                decode_text(self.input, self.options.contains_key("endOfLine")),
                dir.join(snippet),
            ));
        }
        let (name, _) = snapshot_key(self.name);
        let filepath = dir.join(name);
        let mut source = fs::read_to_string(&filepath)
            .map_err(|error| format!("{}: {error}", filepath.display()))?;
        // Physical inputs still contain the markers recorded as offsets in the snapshot.
        extract_markers(&mut source);
        Ok((source, filepath))
    }

    pub fn expected(&self, id: &str) -> Option<String> {
        let first = decode_text(self.output, self.options.contains_key("endOfLine"));
        stable::output(&format!("{id} format {}", self.number), first)
    }
}

pub(super) fn snapshot_key(name: &str) -> (&str, &str) {
    match name.split_once(" - {") {
        Some((path, _)) => (path, &name[path.len() + " - ".len()..]),
        None => (name, ""),
    }
}

// Jest escapes backticks, backslashes and template interpolation in the snapshot file.
// With an explicit endOfLine option Prettier also labels each line ending.
pub(super) fn decode_text(raw: &str, line_endings: bool) -> String {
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
    if line_endings {
        source = source
            .replace("<CR>\n", "\r")
            .replace("<CRLF>\n", "\r\n")
            .replace("<LF>\n", "\n");
    }
    source
}

#[derive(Default)]
pub(super) struct Results {
    migration: Migration,
    tested: usize,
    passed: usize,
    idempotence_checks: usize,
    rejected: Vec<String>,
    mismatched: Vec<String>,
    unstable: Vec<String>,
    excluded: Vec<String>,
    known: BTreeMap<&'static str, Vec<String>>,
}

impl Results {
    pub fn exclude(&mut self, id: &str, reason: &str, filtered: bool) {
        let message = format!("{id} ({reason})");
        if filtered {
            println!("Excluded: {message}");
        }
        self.excluded.push(message);
    }

    pub fn check_output<E: std::fmt::Display>(
        &mut self,
        id: String,
        first: Result<String, E>,
        expected: &str,
        format: impl Fn(&str) -> Result<String, E>,
        range: bool,
        debug: bool,
    ) -> Result<(), String> {
        self.tested += 1;
        let actual = first.as_deref().ok();
        let matched = actual == Some(expected);
        let mut unstable = false;
        if !range {
            let replays = Replays::check(actual, Some(expected), |input| {
                let output = format(input);
                let replay = match &output {
                    Ok(text) => Replay::compare(input, text),
                    Err(_) => Replay::Rejected,
                };
                if debug && replay != Replay::Unchanged {
                    let pass = if Some(input) == actual {
                        "Second pass"
                    } else {
                        "Prettier output"
                    };
                    println!(
                        "{id} --- {pass}\n{}",
                        output.unwrap_or_else(|e| e.to_string())
                    );
                }
                Ok(replay)
            })?;
            self.migration.record(&replays);
            if debug && let Some(prettier) = replays.prettier {
                println!("{id} --- Prettier output: {prettier:?}");
            }
            self.idempotence_checks += usize::from(replays.swc.is_some());
            unstable = replays.idempotent() == Some(false);
        }
        let actual = match first {
            Ok(text) => text,
            Err(error) => {
                if debug {
                    println!("{id}: {error}");
                }
                self.rejected.push(id);
                return Ok(());
            }
        };
        if matched && !unstable {
            self.passed += 1;
            return Ok(());
        }
        if debug {
            println!("{id}");
            print_text_diff(expected, &actual);
        }
        if !matched {
            // A divergence only describes stable output. Never classify
            // a rejected or non-idempotent result as intentional.
            let (path, options) = snapshot_key(&id);
            if !unstable
                && let Some(reason) =
                    KNOWN_DIVERGENCES.reason_for_fixture(path, options, Some(&actual))
            {
                self.known.entry(reason).or_default().push(id);
                return Ok(());
            }
            self.mismatched.push(id.clone());
        }
        if unstable {
            self.unstable.push(id);
        }
        Ok(())
    }

    pub fn report(&self, language: &str, scope: &str) -> Result<String, String> {
        self.report_for(
            language,
            &format!("{scope} (files and snippets)"),
            &format!("prettier {PRETTIER_COMPATIBILITY_VERSION}"),
            PRETTIER_FIXTURE_REVISION,
        )
    }

    pub fn report_for(
        &self,
        language: &str,
        scope: &str,
        reference: &str,
        revision: &str,
    ) -> Result<String, String> {
        let stale = KNOWN_DIVERGENCES.stale_fixtures(
            &[language],
            self.known.values().flatten().map(|id| snapshot_key(id)),
        );
        if !stale.is_empty() {
            return Err(stale.join("\n"));
        }
        let tested = self.tested;
        if tested == 0 {
            return Err(format!("no {language} formatting comparisons"));
        }
        let formatted = tested - self.rejected.len();
        let known = self.known.values().map(Vec::len).sum::<usize>();
        let mismatched = self.mismatched.len() + known;
        let matched = formatted - mismatched;
        let rate = 100.0 * self.passed as f64 / tested as f64;
        let mut report = format!(
            "formatter * {reference} * {language}\n========================================\nFixture revision: {revision}\nScope: {scope}\n"
        );
        writeln!(report, "Passed: {}/{tested} ({rate:.2}%)", self.passed).unwrap();
        writeln!(report, "Snapshot matched: {matched}/{tested}").unwrap();
        writeln!(report, "Mismatched: {mismatched}/{tested}").unwrap();
        if known > 0 {
            writeln!(report, "Known mismatches: {known}/{tested}").unwrap();
            writeln!(
                report,
                "Unexplained mismatches: {}/{tested}",
                self.mismatched.len()
            )
            .unwrap();
        }
        writeln!(report, "Parse errors: {}/{tested}", self.rejected.len()).unwrap();
        writeln!(
            report,
            "Not idempotent: {}/{}",
            self.unstable.len(),
            self.idempotence_checks
        )
        .unwrap();
        self.migration.write_report(&mut report);
        if !self.excluded.is_empty() {
            writeln!(report, "Excluded: {}", self.excluded.len()).unwrap();
        }
        for (heading, cases) in [
            ("Mismatched", &self.mismatched),
            ("Parse errors", &self.rejected),
            ("Not idempotent", &self.unstable),
            ("Excluded", &self.excluded),
        ] {
            if cases.is_empty() {
                continue;
            }
            writeln!(report, "\n# {heading}\n").unwrap();
            for id in cases {
                writeln!(report, "- {id}").unwrap();
            }
        }
        if known > 0 {
            report.push_str("\n# Known divergences\n");
            for (reason, ids) in &self.known {
                writeln!(report, "\n## {reason}\n").unwrap();
                for id in ids {
                    writeln!(report, "- {id}").unwrap();
                }
            }
        }
        println!("{language} passed {}/{tested} ({rate:.2}%)", self.passed);
        Ok(report)
    }
}

#[derive(Clone, Copy)]
pub(super) enum Scope {
    Documents,
    DocumentsAndRanges,
}

impl Scope {
    fn description(self) -> &'static str {
        match self {
            Self::Documents => "whole-document format snapshots",
            Self::DocumentsAndRanges => "whole-document and range format snapshots",
        }
    }
}

/// Single-parser suites configure each case once, then run the same formatter
/// on its own output. A selection cannot reuse offsets after an edit.
pub(super) fn run_snapshots<F, E>(
    language: &str,
    scope: Scope,
    configure: impl Fn(&str, &mut OptionSet) -> Result<F, String>,
) -> Result<Option<String>, String>
where
    F: Fn(&str) -> Result<String, E>,
    E: std::fmt::Display,
{
    let filter = env::var("PRETTIER_FILTER").ok().filter(|s| !s.is_empty());
    let mut results = Results::default();
    for (group, dir) in snapshot_dirs(language)? {
        let path = dir.join(SNAPSHOT_DIR_NAME).join(SNAPSHOT_FILE_NAME);
        let contents = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        for entry in contents.split("\nexports[`").skip(1) {
            // Diagnostic snapshots have no expected formatted output.
            if entry
                .lines()
                .nth(1)
                .is_some_and(|line| line.starts_with('"'))
            {
                continue;
            }
            let entry = strip_snapshot_gutter(entry);
            let mut case = Snapshot::read(&entry).ok_or_else(|| {
                format!(
                    "invalid snapshot in {}: {:?}",
                    path.display(),
                    entry.lines().next()
                )
            })?;
            if case.parser != language {
                continue;
            }
            let id = format!("{language}/{group}/{}", case.name);
            if filter.as_ref().is_some_and(|filter| !id.contains(filter)) {
                continue;
            }
            let range =
                case.options.contains_key("rangeStart") || case.options.contains_key("rangeEnd");
            // A cursor position or a selection needs its own API. Formatting
            // the whole input would measure a different operation.
            if case.options.contains_key("cursorOffset")
                || (range && matches!(scope, Scope::Documents))
            {
                continue;
            }
            if let Some(option) = super::options::take_file_pragma(&mut case.options) {
                results.exclude(&id, option, filter.is_some());
                continue;
            }
            let Some(expected) = case.expected(&id) else {
                results.exclude(&id, "unstable Prettier output", filter.is_some());
                continue;
            };
            let (source, _) = case.source(&dir, &format!("snippet.{language}"))?;
            let format = configure(&source, &mut case.options).map_err(|e| format!("{id}: {e}"))?;
            results.check_output(
                id,
                format(&source),
                &expected,
                format,
                range,
                filter.is_some(),
            )?;
        }
    }
    if filter.is_some() {
        return Ok(None);
    }
    results.report(language, scope.description()).map(Some)
}
