use swc_next_formatter_host::{
    FormatContext, FormatEdit, FormatSession, RangeDocument, RangeDocumentProducer, selected_text,
};
use swc_next_toml_parser::{Span, span_text};

use crate::{Error, FormatOptions, SyntaxOptions, TomlDocumentProducer, build};

pub type FormatRangeError = swc_next_formatter_host::FormatRangeError<Error>;

/// Expand a UTF-8 byte range to complete top-level entries with their trailing
/// comments. The entire file must be syntactically sound. Empty selections,
/// gaps between entries and unchanged results produce no edit.
pub fn format_range(
    source: &str,
    requested: impl Into<Span>,
    options: FormatOptions,
) -> Result<Option<FormatEdit>, FormatRangeError> {
    let session = FormatSession::new(options.layout);
    let Some(doc) =
        session.produce_range(&TomlDocumentProducer, source, requested, &options.syntax)?
    else {
        return Ok(None);
    };
    let source_range = doc.source_range();
    let replacement = doc.print(options.layout);
    Ok(
        (span_text(source, source_range) != replacement).then_some(FormatEdit {
            source_range,
            replacement,
        }),
    )
}

impl RangeDocumentProducer for TomlDocumentProducer {
    type RangeError = FormatRangeError;

    fn produce_range<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        requested: Span,
        options: &SyntaxOptions,
    ) -> Result<Option<RangeDocument<'a>>, FormatRangeError> {
        let text = selected_text::<Error>(source, requested)?;
        if text.is_empty() {
            return Ok(None);
        }
        if text.len() == source.len() {
            let doc = self.write(context, source, *options)?.finish();
            return Ok(Some(RangeDocument::whole(context.allocator(), source, doc)));
        }
        let (writer, selected) = build(context, source, *options, Some(requested))?;
        Ok(selected.map(|span| RangeDocument::from_source_line(source, span, writer.finish())))
    }
}
