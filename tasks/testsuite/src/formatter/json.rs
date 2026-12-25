//! JSON, JSONC and JSON.stringify formatting against Prettier's JSON suite.

use std::{env, fs, range::Range};

use swc_next_formatter::json::{
    self, FormatOptions, JsonDocumentProducer, SourceKind, SyntaxOptions,
};
use swc_next_formatter_host::FormatSession;
use swc_next_formatter_js::{ObjectWrap, TrailingCommas};

use super::{
    SNAPSHOT_DIR_NAME, SNAPSHOT_FILE_NAME,
    options::format_options,
    print_text_diff,
    range::{FixtureRange, format_selection, strip_snapshot_gutter},
    snapshot::{Results, Snapshot, snapshot_dirs},
};

impl Results {
    fn compare(
        &mut self,
        id: &str,
        mut case: Snapshot<'_>,
        source: &str,
        kind: SourceKind,
        debug: bool,
    ) -> Result<(), String> {
        let Some(expected) = case.expected(id) else {
            self.exclude(id, "unstable Prettier output", debug);
            return Ok(());
        };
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
        let actual = match format_selection(
            source,
            range,
            || json::format(source, kind, options),
            |range| json::format_range(source, range, kind, options),
        ) {
            Ok(output) => {
                check_document_printer(source, range, kind, options, &output)?;
                Ok(output)
            }
            // Prettier accepts some non-standard syntax under its JSON parser.
            Err(json::FormatRangeError::Format(error)) => Err(error),
            Err(error) => return Err(error.to_string()),
        };
        self.check_output(
            id.to_string(),
            actual,
            &expected,
            |input| json::format(input, kind, options),
            range.is_some(),
            debug,
        )
    }
}

fn check_document_printer(
    source: &str,
    range: Option<Range<u32>>,
    kind: SourceKind,
    options: FormatOptions,
    actual: &str,
) -> Result<(), String> {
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
        .map_err(|error| error.to_string())?;
    let mut printed = source.to_owned();
    if let Some(doc) = doc {
        let range = doc.source_range();
        printed.replace_range(
            range.start as usize..range.end as usize,
            &doc.print(options.layout),
        );
    }
    if printed != actual {
        print_text_diff(&printed, actual);
        return Err("JSON text and document printers disagree".into());
    }
    Ok(())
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
    let scope = "whole-document and range format snapshots";
    Ok(vec![
        ("json", json.report("json", scope)?),
        ("jsonc", jsonc.report("jsonc", scope)?),
        ("json-stringify", stringify.report("json-stringify", scope)?),
    ])
}
