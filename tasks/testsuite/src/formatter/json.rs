//! JSON, JSONC and JSON.stringify formatting against Prettier's JSON suite.

use std::{env, fmt::Write, fs};

use swc_next_formatter::json::{
    self, FormatOptions, JsonDocumentProducer, SourceKind, SyntaxOptions,
};
use swc_next_formatter_host::FormatSession;
use swc_next_formatter_js::{ObjectWrap, TrailingCommas};

use super::{
    PRETTIER_COMPATIBILITY_VERSION, PRETTIER_FIXTURE_REVISION, SNAPSHOT_DIR_NAME,
    SNAPSHOT_FILE_NAME,
    options::format_options,
    print_text_diff,
    range::{FixtureRange, format_selection, strip_snapshot_gutter},
    snapshot::{Snapshot, snapshot_dirs},
};

#[derive(Default)]
struct Results {
    tested: usize,
    passed: usize,
    idempotence_checks: usize,
    rejected: Vec<String>,
    mismatched: Vec<String>,
    unstable: Vec<String>,
}

impl Results {
    fn compare(
        &mut self,
        id: &str,
        mut case: Snapshot<'_>,
        source: &str,
        kind: SourceKind,
        debug: bool,
    ) -> Result<(), String> {
        let range = FixtureRange::take(&mut case.options)?.byte_range(source)?;
        let options = format_options(&case.options, source)?.js;
        let options = FormatOptions {
            layout: options.into(),
            syntax: SyntaxOptions {
                bracket_spacing: options.bracket_spacing,
                preserve_object_breaks: options.object_wrap == ObjectWrap::Preserve,
                trailing_commas: options.trailing_commas != TrailingCommas::None,
                ..Default::default()
            },
        };
        self.tested += 1;
        let is_range = range.is_some();
        let actual = match format_selection(
            source,
            range,
            || json::format(source, kind, options),
            |range| json::format_range(source, range, kind, options),
        ) {
            Ok(output) => output,
            Err(json::FormatRangeError::Format(error)) => {
                // Prettier accepts some non-standard syntax even under its JSON parser.
                self.rejected.push(id.into());
                if debug {
                    println!("[{}] {id}: {error}", case.parser);
                }
                return Ok(());
            }
            Err(error) => return Err(error.to_string()),
        };
        // Whole-source range Docs include the BOM and final newline, just
        // like the text API. Check both printers with the same source context.
        let session = FormatSession::new(options.layout);
        let doc = session
            .produce_range(
                &JsonDocumentProducer::new(kind),
                source,
                range.unwrap_or_else(|| (0..source.len() as u32).into()),
                &options.syntax,
            )
            .map_err(|error| format!("{id}: {error}"))?;
        let mut printed = source.to_owned();
        if let Some(doc) = doc {
            let range = doc.source_range();
            printed.replace_range(
                range.start as usize..range.end as usize,
                &doc.print(options.layout),
            );
        }
        if printed != actual {
            print_text_diff(&printed, &actual);
            return Err(format!("{id}: JSON text and document printers disagree"));
        }
        // A range leaves the rest of the file untouched and may shift the
        // requested offsets. Only whole documents have a second-pass check.
        let difference = if is_range {
            None
        } else {
            self.idempotence_checks += 1;
            match json::format(&actual, kind, options) {
                Ok(output) if output == actual => None,
                Ok(output) => Some(output),
                Err(error) => Some(error.to_string()),
            }
        };
        let expected = case.expected();
        if actual == expected && difference.is_none() {
            self.passed += 1;
            return Ok(());
        }
        if actual != expected {
            self.mismatched.push(id.into());
        }
        if difference.is_some() {
            self.unstable.push(id.into());
        }
        if debug {
            println!("[{}] {id}", case.parser);
            print_text_diff(&expected, &actual);
            if let Some(replay) = difference {
                println!("--- Second pass\n{replay}");
            }
        }
        Ok(())
    }

    fn report(&self, language: &str) -> Result<String, String> {
        let tested = self.tested;
        if tested == 0 {
            return Err(format!("no {language} formatting comparisons"));
        }
        let formatted = tested - self.rejected.len();
        let matched = formatted - self.mismatched.len();
        let rate = 100.0 * self.passed as f64 / tested as f64;
        let mut report = format!(
            "formatter * prettier {PRETTIER_COMPATIBILITY_VERSION} * {language}\n========================================\nFixture revision: {PRETTIER_FIXTURE_REVISION}\nScope: whole-document and range format snapshots (files and snippets)\n"
        );
        writeln!(report, "Passed: {}/{tested} ({rate:.2}%)", self.passed).unwrap();
        writeln!(report, "Snapshot matched: {matched}/{tested}").unwrap();
        writeln!(report, "Mismatched: {}/{tested}", self.mismatched.len()).unwrap();
        writeln!(report, "Parse errors: {}/{tested}", self.rejected.len()).unwrap();
        writeln!(
            report,
            "Not idempotent: {}/{}",
            self.unstable.len(),
            self.idempotence_checks
        )
        .unwrap();
        for (heading, cases) in [
            ("Mismatched", &self.mismatched),
            ("Parse errors", &self.rejected),
            ("Not idempotent", &self.unstable),
        ] {
            if cases.is_empty() {
                continue;
            }
            writeln!(report, "\n# {heading}\n").unwrap();
            for id in cases {
                writeln!(report, "- {id}").unwrap();
            }
        }
        println!("{language} passed {}/{tested} ({rate:.2}%)", self.passed);
        Ok(report)
    }
}

/// The parsers share a fixture tree. A single file can have different reference
/// outputs for each parser, including several numbered snapshots per option set.
pub fn run_json_conformance() -> Result<Vec<(&'static str, String)>, String> {
    let filter = env::var("PRETTIER_FILTER").ok().filter(|s| !s.is_empty());
    let mut json = Results::default();
    let mut jsonc = Results::default();
    let mut stringify = Results::default();
    for (group, dir) in snapshot_dirs("json")? {
        let path = dir.join(SNAPSHOT_DIR_NAME).join(SNAPSHOT_FILE_NAME);
        let contents = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        for entry in contents.split("\nexports[`").skip(1) {
            // Parser-error snapshots contain a quoted diagnostic without formatted output.
            if entry
                .lines()
                .nth(1)
                .is_some_and(|line| line.starts_with('"'))
            {
                continue;
            }
            let entry = strip_snapshot_gutter(entry);
            let case = Snapshot::read(&entry)
                .ok_or_else(|| format!("invalid snapshot in {}", path.display()))?;
            let (results, kind) = match case.parser {
                "json" => (&mut json, SourceKind::Json),
                "jsonc" => (&mut jsonc, SourceKind::Jsonc),
                "json-stringify" => (&mut stringify, SourceKind::JsonStringify),
                _ => continue,
            };
            let id = format!("json/{group}/{}", case.name);
            if filter.as_ref().is_some_and(|filter| !id.contains(filter)) {
                continue;
            }
            let (source, _) = case.source(&dir, "snippet.json")?;
            results
                .compare(&id, case, &source, kind, filter.is_some())
                .map_err(|e| format!("{id}: {e}"))?;
        }
    }
    if filter.is_some() {
        return Ok(Vec::new());
    }
    Ok(vec![
        ("json", json.report("json")?),
        ("jsonc", jsonc.report("jsonc")?),
        ("json-stringify", stringify.report("json-stringify")?),
    ])
}
