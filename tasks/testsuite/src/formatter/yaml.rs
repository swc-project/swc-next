//! Compare YAML documents with the pinned Prettier suite and reformat every result.

use std::{env, fs};

use swc_next_formatter::yaml::{self, FormatOptions, ProseWrap, SyntaxOptions};
use swc_next_formatter_js::{QuoteStyle, TrailingCommas};

use super::{
    SNAPSHOT_DIR_NAME, SNAPSHOT_FILE_NAME,
    options::format_options,
    print_text_diff,
    range::strip_snapshot_gutter,
    snapshot::{Results, Snapshot, snapshot_dirs},
};

pub fn run_yaml_conformance() -> Result<Option<String>, String> {
    let filter = env::var("PRETTIER_FILTER").ok().filter(|s| !s.is_empty());
    let mut results = Results::default();
    for (group, dir) in snapshot_dirs("yaml")? {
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
            if case.parser != "yaml" {
                continue;
            }
            let id = format!("yaml/{group}/{}", case.name);
            if filter.as_ref().is_some_and(|filter| !id.contains(filter)) {
                continue;
            }
            let (source, _) = case.source(&dir, "snippet.yaml")?;
            let insert_pragma = case
                .options
                .remove("insertPragma")
                .is_some_and(|v| v == true);
            let require_pragma = case
                .options
                .remove("requirePragma")
                .is_some_and(|v| v == true);
            let common = format_options(&case.options, &source)?.js;
            let options = FormatOptions {
                layout: common.into(),
                syntax: SyntaxOptions {
                    single_quote: common.quote_style == QuoteStyle::Single,
                    bracket_spacing: common.bracket_spacing,
                    trailing_commas: common.trailing_commas != TrailingCommas::None,
                    prose_wrap: match case.options.get("proseWrap").and_then(|v| v.as_str()) {
                        Some("always") => ProseWrap::Always,
                        Some("never") => ProseWrap::Never,
                        _ => ProseWrap::Preserve,
                    },
                },
                insert_pragma,
                require_pragma,
            };
            results.tested += 1;
            let actual = match yaml::format(&source, options) {
                Ok(actual) => actual,
                Err(error) => {
                    if filter.is_some() {
                        println!("{id}: {error}\n{source}");
                    }
                    results.rejected.push(id);
                    continue;
                }
            };
            let expected = case.expected();
            results.idempotence_checks += 1;
            let second = yaml::format(&actual, options).unwrap_or_else(|error| error.to_string());
            if actual == expected && actual == second {
                results.passed += 1;
                continue;
            }
            if filter.is_some() {
                println!("{id}");
                print_text_diff(&expected, &actual);
                if second != actual {
                    println!("--- Second pass\n{second}");
                }
            }
            if actual != expected {
                results.mismatched.push(id.clone());
            }
            if actual != second {
                results.unstable.push(id);
            }
        }
    }
    if filter.is_some() {
        return Ok(None);
    }
    results
        .report("yaml", "whole-document format snapshots")
        .map(Some)
}
