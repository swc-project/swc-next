//! Compare whole GraphQL documents and selections with Prettier's snapshots.

use swc_next_formatter::graphql::{self, FormatOptions, SyntaxOptions};

use super::{
    options::format_options,
    range::{FixtureRange, format_selection},
    snapshot::run_snapshots,
};

pub fn run_graphql_conformance() -> Result<Option<String>, String> {
    run_snapshots(
        "graphql",
        "whole-document and range format snapshots",
        |source, options| {
            let range = FixtureRange::take(options)?.byte_range(source)?;
            let insert_pragma = options.remove("insertPragma").is_some_and(|v| v == true);
            let require_pragma = options.remove("requirePragma").is_some_and(|v| v == true);
            let common = format_options(options, source)?.js;
            let options = FormatOptions {
                layout: common.into(),
                syntax: SyntaxOptions {
                    bracket_spacing: common.bracket_spacing,
                },
                insert_pragma,
                require_pragma,
            };
            Ok(move |input: &str| {
                format_selection(
                    input,
                    range,
                    || graphql::format(input, options),
                    |range| graphql::format_range(input, range, options),
                )
            })
        },
    )
}
