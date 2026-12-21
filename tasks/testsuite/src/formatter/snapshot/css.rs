//! Whole stylesheets and selections from the CSS, SCSS and Less fixture trees.

use swc_next_formatter::css::{self, Dialect, FormatOptions, SyntaxOptions};
use swc_next_formatter_js::{QuoteStyle, TrailingCommas};

use super::{Scope, run_snapshots};
use crate::formatter::{
    ConformanceOutput, OptionSet,
    options::format_options,
    range::{FixtureRange, format_selection},
};

impl ConformanceOutput {
    /// Compare a stylesheet suite with its primary parser's reference output.
    pub fn stylesheet(language: &str) -> Self {
        match run_stylesheet(language) {
            Ok(report) => Self {
                report,
                structural_errors: Vec::new(),
            },
            Err(error) => Self {
                report: None,
                structural_errors: vec![error],
            },
        }
    }
}

fn run_stylesheet(language: &str) -> Result<Option<String>, String> {
    let dialect = Dialect::from_extension(language)
        .ok_or_else(|| format!("unknown stylesheet dialect {language}"))?;
    run_snapshots(language, Scope::DocumentsAndRanges, |source, options| {
        let range = FixtureRange::take(options)?.byte_range(source)?;
        let options = stylesheet_options(dialect, source, options)?;
        Ok(move |input: &str| {
            format_selection(
                input,
                range,
                || css::format(input, options),
                |range| css::format_range(input, range, options),
            )
        })
    })
}

fn stylesheet_options(
    dialect: Dialect,
    source: &str,
    options: &mut OptionSet,
) -> Result<FormatOptions, String> {
    let insert_pragma = options.remove("insertPragma").is_some_and(|v| v == true);
    let require_pragma = options.remove("requirePragma").is_some_and(|v| v == true);
    let common = format_options(options, source)?;
    Ok(FormatOptions {
        layout: common.js.into(),
        embedded: swc_next_formatter_host::EmbeddedOptions {
            enabled: common.embeds,
            ..Default::default()
        },
        syntax: SyntaxOptions {
            dialect,
            single_quote: common.js.quote_style == QuoteStyle::Single,
            trailing_commas: common.js.trailing_commas != TrailingCommas::None,
        },
        insert_pragma,
        require_pragma,
    })
}

#[cfg(test)]
mod tests {
    use swc_next_formatter_core::{IndentStyle, LineEnding};

    use super::{Dialect, OptionSet, stylesheet_options};

    #[test]
    fn fixture_options() {
        let mut options = OptionSet::from([
            ("printWidth".into(), 52.into()),
            ("tabWidth".into(), 4.into()),
            ("useTabs".into(), true.into()),
            ("endOfLine".into(), "auto".into()),
            ("singleQuote".into(), true.into()),
            ("trailingComma".into(), "none".into()),
            ("insertPragma".into(), true.into()),
            ("embeddedLanguageFormatting".into(), "off".into()),
        ]);
        let actual = stylesheet_options(Dialect::Scss, "$n: 1;\r\n", &mut options).unwrap();
        assert_eq!(actual.layout.line_width, 52);
        assert_eq!(actual.layout.indent_style, IndentStyle::Tab);
        assert_eq!(actual.layout.indent_width.value(), 4);
        assert_eq!(actual.layout.line_ending, LineEnding::CrLf);
        assert_eq!(actual.syntax.dialect, Dialect::Scss);
        assert!(actual.syntax.single_quote);
        assert!(!actual.syntax.trailing_commas);
        assert!(actual.insert_pragma);
        assert!(!actual.embedded.enabled);
        assert!(!actual.require_pragma);

        let mut options = OptionSet::from([("requirePragma".into(), true.into())]);
        let actual = stylesheet_options(Dialect::Less, "@n: 1;", &mut options).unwrap();
        assert_eq!(actual.syntax.dialect, Dialect::Less);
        assert!(!actual.syntax.single_quote);
        assert!(actual.syntax.trailing_commas);
        assert!(!actual.insert_pragma);
        assert!(actual.require_pragma);
        assert!(actual.embedded.enabled);
    }
}
