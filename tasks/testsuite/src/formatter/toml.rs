//! Whole-document fixtures from the TOML plugin's Vitest suite.

use std::env;

use swc_next_formatter::toml::{self, FormatOptions, SyntaxOptions};
use swc_next_formatter_js::QuoteStyle;

use super::{
    OptionSet,
    options::format_options,
    plugin::{fixture_revision, read_document},
    snapshot::{Results, decode_text},
};
use crate::util::crate_root;

const PLUGIN: &str = "prettier-plugin-toml";
const VERSION: &str = "4.1.0";

// The fixture driver passes only the parser and filepath to Prettier. Apply
// the plugin's defaults here, independently of the native TOML defaults.
fn plugin_options(source: &str) -> Result<FormatOptions, String> {
    let common = format_options(&OptionSet::new(), source)?.js;
    Ok(FormatOptions {
        layout: common.into(),
        syntax: SyntaxOptions::prettier(
            common.quote_style == QuoteStyle::Single,
            common.bracket_spacing,
        ),
    })
}

// On rejection the plugin snapshots a diagnostic with a numbered code frame.
fn diagnostic_position(expected: &str) -> Option<(usize, usize)> {
    // Formatted documents end in a newline, even when a multiline string
    // contains text resembling an error frame.
    if expected.ends_with('\n') {
        return None;
    }
    let mut lines = expected.lines();
    let marked = lines.find_map(|line| line.strip_prefix("> "))?;
    let line = marked.split_once(" | ")?.0.trim().parse().ok()?;
    let column = lines.next()?.split_once("| ")?.1.find('^')?;
    Some((line, column))
}

pub fn run_toml_conformance() -> Result<Option<String>, String> {
    let root = crate_root()
        .join("fixtures")
        .join(PLUGIN)
        .join("packages/toml");
    let revision = fixture_revision(&root, PLUGIN, VERSION)?;
    let test = root.join("test");
    let snapshots = read_document(&test.join("__snapshots__/fixtures.spec.ts.snap"))?;
    let filter = env::var("PRETTIER_FILTER").ok().filter(|s| !s.is_empty());
    let mut results = Results::default();
    for entry in snapshots.split("\nexports[`").skip(1) {
        let (name, value) = entry
            .strip_prefix("parser and printer > should format ")
            .and_then(|s| s.split_once(" fixture correctly 1`] = `\n\""))
            .filter(|(name, _)| name.ends_with(".toml") && !name.contains(['/', '\\']))
            .ok_or("unexpected TOML fixture snapshot header")?;
        let id = format!("toml/{name}");
        if filter.as_ref().is_some_and(|filter| !id.contains(filter)) {
            continue;
        }
        let raw = value
            .trim_end()
            .strip_suffix("\"\n`;")
            .ok_or_else(|| format!("{id}: invalid Vitest string snapshot"))?;
        let expected = decode_text(raw, false);
        let source = read_document(&test.join("fixtures").join(name))?;
        let options = plugin_options(&source)?;
        let format = |input: &str| toml::format(input, options);
        let first = format(&source);
        if let Some(position) = diagnostic_position(&expected) {
            let error = first
                .err()
                .ok_or_else(|| format!("{id}: expected a syntax error"))?;
            let prefix = &source[..error.span.start as usize];
            let line = prefix.split('\n').count();
            let column = prefix.rsplit('\n').next().unwrap().chars().count();
            if (line, column) != position {
                return Err(format!(
                    "{id}: unexpected error position at ({line}, {column})"
                ));
            }
            results.exclude(&id, "syntax error (position verified)", filter.is_some());
            continue;
        }
        results.check_output(id, first, &expected, format, false, filter.is_some())?;
    }
    if filter.is_some() {
        return Ok(None);
    }
    results
        .report_for(
            "toml",
            "whole-document Vitest snapshots",
            &format!("{PLUGIN} {VERSION}"),
            &revision,
        )
        .map(Some)
}
