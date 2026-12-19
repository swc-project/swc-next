//! Compare YAML documents with the pinned Prettier suite and reformat every result.

use swc_next_formatter::yaml::{self, FormatOptions, ProseWrap, SyntaxOptions};
use swc_next_formatter_js::{QuoteStyle, TrailingCommas};

use super::{options::format_options, snapshot::run_snapshots};

pub fn run_yaml_conformance() -> Result<Option<String>, String> {
    run_snapshots(
        "yaml",
        "whole-document format snapshots",
        |source, options| {
            let insert_pragma = options.remove("insertPragma").is_some_and(|v| v == true);
            let require_pragma = options.remove("requirePragma").is_some_and(|v| v == true);
            let common = format_options(options, source)?.js;
            let options = FormatOptions {
                layout: common.into(),
                syntax: SyntaxOptions {
                    single_quote: common.quote_style == QuoteStyle::Single,
                    bracket_spacing: common.bracket_spacing,
                    trailing_commas: common.trailing_commas != TrailingCommas::None,
                    prose_wrap: match options.get("proseWrap").and_then(|v| v.as_str()) {
                        Some("always") => ProseWrap::Always,
                        Some("never") => ProseWrap::Never,
                        _ => ProseWrap::Preserve,
                    },
                },
                insert_pragma,
                require_pragma,
            };
            Ok(move |input: &str| yaml::format(input, options))
        },
    )
}
