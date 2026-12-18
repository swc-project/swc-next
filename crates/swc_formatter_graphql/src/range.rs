use std::range::Range;

use swc_next_formatter_core::Writer;
use swc_next_formatter_host::{
    FormatContext, FormatEdit, FormatSession, RangeDocument, RangeDocumentProducer, selected_text,
};
use swc_next_graphql_parser::{SyntaxKind as K, span_text};

use crate::{
    Error, FormatOptions, Formatter, GraphqlDocumentProducer, SyntaxOptions, has_pragma,
    syntax::{self, items},
};

/// Invalid source selection or a GraphQL parse failure.
pub type FormatRangeError = swc_next_formatter_host::FormatRangeError<Error>;

/// Format the top-level definitions intersecting a half-open UTF-8 byte range.
/// Empty selections, gaps between definitions, ignored definitions and
/// unchanged output yield no edit.
/// Selecting the entire file also applies the file's final line ending.
pub fn format_range(
    source: &str,
    requested: impl Into<Range<u32>>,
    options: FormatOptions,
) -> Result<Option<FormatEdit>, FormatRangeError> {
    let requested = requested.into();
    selected_text::<Error>(source, requested)?;
    if requested.start == requested.end || options.require_pragma && !has_pragma(source) {
        return Ok(None);
    }
    let session = FormatSession::new(options.layout);
    let (source_range, replacement) = if requested.start == 0
        && requested.end as usize == source.len()
    {
        (requested, crate::format(source, options)?)
    } else {
        let Some(doc) =
            session.produce_range(&GraphqlDocumentProducer, source, requested, &options.syntax)?
        else {
            return Ok(None);
        };
        (doc.source_range(), doc.print(options.layout))
    };
    Ok(
        (span_text(source, source_range) != replacement).then_some(FormatEdit {
            source_range,
            replacement,
        }),
    )
}

impl RangeDocumentProducer for GraphqlDocumentProducer {
    type RangeError = FormatRangeError;

    fn produce_range<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        requested: Range<u32>,
        options: &SyntaxOptions,
    ) -> Result<Option<RangeDocument<'a>>, FormatRangeError> {
        if selected_text::<Error>(source, requested)?.is_empty() {
            return Ok(None);
        }
        let mut w = Writer::new(context.allocator());
        if requested.start == 0 && requested.end as usize == source.len() {
            if source.starts_with('\u{feff}') {
                w.text("\u{feff}");
            }
            crate::write_document(&mut w, source, *options)?;
            return Ok(Some(RangeDocument::new(requested, "", "", w.finish())));
        }
        let (tokens, ignore_markers) = syntax::parse(source)?;
        let bounds = (0..source.len() as u32).into();
        let mut selected = None;
        for item in items(source, &tokens, K::Document, bounds, &ignore_markers) {
            if item.span.start >= requested.end {
                break;
            }
            if item.span.end <= requested.start || item.ignored {
                continue;
            }
            selected.get_or_insert(item.span).end = item.span.end;
        }
        let Some(Range { start, end }) = selected else {
            return Ok(None);
        };
        let prefix = source[..start as usize]
            .rsplit(['\r', '\n'])
            .next()
            .unwrap();
        let line = prefix.trim_start_matches('\u{feff}');
        let indent = &line[..line.len() - line.trim_start_matches([' ', '\t']).len()];
        let begin = tokens.partition_point(|t| t.span.start < start);
        let finish = tokens.partition_point(|t| t.span.end <= end);
        Formatter {
            source,
            options: *options,
            ignore_markers,
        }
        .definitions(&mut w, &tokens[begin..finish], start, end);
        Ok(Some(RangeDocument::new(
            start..end,
            prefix,
            indent,
            w.finish(),
        )))
    }
}
