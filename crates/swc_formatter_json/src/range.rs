use std::range::Range;

use swc_next_formatter_host::{
    DocumentProducer, FormatContext, FormatEdit, FormatSession, RangeDocument,
    RangeDocumentProducer, selected_text,
};
use swc_next_json_parser::{Error, Event, EventKind, ParseOptions, Sink, span_text};

use crate::{
    FormatOptions, Formatter, JsonDocumentProducer, SourceKind, SyntaxOptions, format,
    ignore::{Action, Ignore},
    missing_value_at_eof, parse_tokens,
};

/// An invalid source selection or a failure to parse the JSON document.
pub type FormatRangeError = swc_next_formatter_host::FormatRangeError<Error>;

#[derive(Clone, Copy)]
pub(super) struct Position<'a> {
    pub prefix: &'a str,
    pub indent: &'a str,
}

struct Selection<'a> {
    range: Range<u32>,
    position: Option<Position<'a>>,
}

impl<'a> Selection<'a> {
    fn whole(source: &str) -> Self {
        Self {
            range: (0..source.len() as u32).into(),
            position: None,
        }
    }

    fn value(source: &'a str, range: Range<u32>) -> Self {
        let prefix = source[..range.start as usize]
            .rsplit(['\r', '\n', '\u{2028}', '\u{2029}'])
            .next()
            .unwrap();
        let line = prefix.trim_start_matches('\u{feff}');
        let indent = &line[..line.len() - line.trim_start_matches([' ', '\t']).len()];
        Self {
            range,
            position: Some(Position { prefix, indent }),
        }
    }

    fn document(
        self,
        context: FormatContext<'a, '_>,
        producer: &JsonDocumentProducer,
        source: &'a str,
        syntax: &SyntaxOptions,
    ) -> Result<RangeDocument<'a>, Error> {
        let Some(position) = self.position else {
            let doc = producer.produce(context, source, syntax)?;
            return Ok(RangeDocument::whole(context.allocator(), source, doc));
        };
        let value = span_text(source, self.range);
        let writer = Formatter::write(
            context,
            value,
            producer.kind,
            producer.syntax(*syntax),
            false,
        )?;
        let doc = RangeDocument::new(
            self.range,
            position.prefix,
            position.indent,
            writer.finish(),
        );
        // Only containers own line layout. Selecting just a key or scalar
        // must leave the surrounding property's indentation alone.
        if value.starts_with(['[', '{']) {
            Ok(doc.with_leading_indent(context.allocator(), source))
        } else {
            Ok(doc)
        }
    }
}

/// Format the smallest complete value covering a half-open UTF-8 byte range.
/// Selecting only a property key selects the key itself and yields no edit.
/// Selections inside a property or value marked with `prettier-ignore` also yield no edit.
/// A selection spanning properties expands to their object. Selecting the
/// entire source is equivalent to [format()], including the final line ending.
/// Stringify and package manifests expand any nonempty selection to the
/// whole document so every property stays in the same layout.
///
/// Empty or unchanged selections yield no edit. Invalid byte boundaries are
/// errors. A nonempty selection validates the complete document.
pub fn format_range(
    source: &str,
    requested: impl Into<Range<u32>>,
    kind: SourceKind,
    options: FormatOptions,
) -> Result<Option<FormatEdit>, FormatRangeError> {
    let Some(selected) = selection(source, requested.into(), kind)? else {
        return Ok(None);
    };
    let mut range = selected.range;
    let replacement = if let Some(position) = selected.position {
        let session = FormatSession::new(options.layout);
        let producer = JsonDocumentProducer::new(kind);
        // Only the general printer resolves tab stops in the leading indentation.
        if position.indent.contains('\t') {
            let doc = selected.document(session.context(), &producer, source, &options.syntax)?;
            range = doc.source_range();
            doc.print(options.layout)
        } else {
            producer.print(
                &session,
                span_text(source, range),
                options.syntax,
                Some(position),
            )?
        }
    } else {
        format(source, kind, options)?
    };
    Ok(
        (span_text(source, range) != replacement).then_some(FormatEdit {
            source_range: range,
            replacement,
        }),
    )
}

impl RangeDocumentProducer for JsonDocumentProducer {
    type RangeError = FormatRangeError;

    fn produce_range<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        requested: Range<u32>,
        options: &SyntaxOptions,
    ) -> Result<Option<RangeDocument<'a>>, FormatRangeError> {
        selection(source, requested, self.kind)?
            .map(|selected| selected.document(context, self, source, options))
            .transpose()
            .map_err(Into::into)
    }
}

fn selection(
    source: &str,
    requested: Range<u32>,
    kind: SourceKind,
) -> Result<Option<Selection<'_>>, FormatRangeError> {
    let text = selected_text(source, requested)?;
    if text.is_empty() {
        return Ok(None);
    }
    if text.len() == source.len()
        || matches!(kind, SourceKind::JsonStringify | SourceKind::PackageJson)
    {
        return Ok(Some(Selection::whole(source)));
    }
    Ok(select_value(source, trimmed(requested.start, text))?)
}

fn trimmed(start: u32, text: &str) -> Range<u32> {
    let content = text.trim_start_matches([' ', '\t', '\r', '\n', '\u{feff}']);
    if content.is_empty() {
        // Keep whitespace between values inside the enclosing container.
        return (start..start + text.len() as u32).into();
    }
    let start = start + (text.len() - content.len()) as u32;
    (start..start + content.trim_ascii_end().len() as u32).into()
}

enum Outcome {
    Searching,
    Ignored,
    Selected(Range<u32>),
}

struct Selector<'a> {
    source: &'a str,
    requested: Range<u32>,
    starts: Vec<u32>,
    outcome: Outcome,
    ignore: Ignore,
}

impl Sink for Selector<'_> {
    #[inline(always)]
    fn event(&mut self, event: Event) {
        use EventKind::*;

        // Values finish inside out. The first complete span covering both ends
        // is their smallest common value. Keep parsing to validate the suffix.
        if !matches!(self.outcome, Outcome::Searching) {
            return;
        }
        match self.ignore.observe(self.source, event) {
            Action::Format => {}
            Action::Skip => return,
            Action::Verbatim(target) => {
                if target.first.span.start <= self.requested.start
                    && self.requested.end <= event.span.end
                {
                    self.outcome = Outcome::Ignored;
                }
                return;
            }
        }
        let start = match event.kind {
            ObjectStart | ArrayStart => {
                self.starts.push(event.span.start);
                return;
            }
            ObjectEnd | ArrayEnd => self.starts.pop().expect("matched closing delimiter"),
            Key | String | Integer | Number | True | False | Null => event.span.start,
            Comma | Colon | LineComment | BlockComment | Invalid | Error(_) => return,
        };
        let end = event.span.end;
        if self.requested.end <= end && start <= self.requested.start {
            self.outcome = Outcome::Selected(Range { start, end });
        }
    }
}

fn select_value(source: &str, requested: Range<u32>) -> Result<Option<Selection<'_>>, Error> {
    let mut selector = Selector {
        source,
        requested,
        starts: Vec::new(),
        outcome: Outcome::Searching,
        ignore: Ignore::default(),
    };
    if let Err(error) = parse_tokens(source, ParseOptions::JSONC, &mut selector) {
        if selector.starts.is_empty()
            && !selector.ignore.in_value()
            && missing_value_at_eof(source, error)
        {
            return Ok(Some(Selection::whole(source)));
        }
        return Err(error);
    }
    let range = match selector.outcome {
        Outcome::Ignored => return Ok(None),
        Outcome::Selected(range) => range,
        // File-level comments belong to the document, outside its root value.
        Outcome::Searching => trimmed(0, source),
    };
    Ok(Some(Selection::value(source, range)))
}
