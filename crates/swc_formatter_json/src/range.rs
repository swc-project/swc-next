use std::{fmt, ops::Range};

use swc_next_formatter_core::Writer;
use swc_next_formatter_host::{
    DocumentProducer, FormatContext, FormatEdit, FormatSession, RangeDocument,
    RangeDocumentProducer,
};
use swc_next_json_parser::{Error, EventKind, ParseOptions, parse};

use crate::{
    FormatOptions, Formatter, JsonDocumentProducer, SourceKind, SyntaxOptions, format,
    ignore::{Action, Ignore},
    missing_value_at_eof,
};

/// An invalid source selection or a failure to parse the JSON document.
#[derive(Debug)]
pub enum FormatRangeError {
    InvalidRange {
        requested: Range<usize>,
        source_len: usize,
    },
    Format(Error),
}

impl fmt::Display for FormatRangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRange {
                requested,
                source_len,
            } => write!(
                f,
                "invalid UTF-8 byte range {requested:?} for source of length {source_len}"
            ),
            Self::Format(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for FormatRangeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidRange { .. } => None,
            Self::Format(error) => Some(error),
        }
    }
}

impl From<Error> for FormatRangeError {
    fn from(error: Error) -> Self {
        Self::Format(error)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Position<'a> {
    pub prefix: &'a str,
    pub indent: &'a str,
}

struct Selection<'a> {
    range: Range<usize>,
    position: Option<Position<'a>>,
}

impl<'a> Selection<'a> {
    fn whole(source: &str) -> Self {
        Self {
            range: 0..source.len(),
            position: None,
        }
    }

    fn value(source: &'a str, range: Range<usize>) -> Self {
        let prefix = source[..range.start]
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
    requested: Range<usize>,
    kind: SourceKind,
    options: FormatOptions,
) -> Result<Option<FormatEdit>, FormatRangeError> {
    let Some(Selection { range, position }) = selection(source, requested, kind)? else {
        return Ok(None);
    };
    let replacement = match position {
        None => format(source, kind, options)?,
        Some(position) => {
            let session = FormatSession::new(options.layout);
            JsonDocumentProducer::new(kind).print(
                session.context(),
                &source[range.clone()],
                options.syntax,
                Some(position),
            )?
        }
    };
    Ok(
        (source[range.clone()] != replacement).then_some(FormatEdit {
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
        requested: Range<usize>,
        options: &SyntaxOptions,
    ) -> Result<Option<RangeDocument<'a>>, FormatRangeError> {
        let Some(Selection { range, position }) = selection(source, requested, self.kind)? else {
            return Ok(None);
        };
        if let Some(position) = position {
            let doc = Formatter::write(
                context,
                &source[range.clone()],
                self.kind,
                self.syntax(*options),
                false,
            )?;
            return Ok(Some(RangeDocument::new(
                range,
                position.prefix,
                position.indent,
                doc.finish(),
            )));
        }
        let mut doc = self.produce(context, source, options)?;
        if source.starts_with('\u{feff}') {
            let mut writer = Writer::new(context.allocator());
            writer.text("\u{feff}");
            writer.write_doc(&doc);
            doc = writer.finish();
        }
        Ok(Some(RangeDocument::new(range, "", "", doc)))
    }
}

fn selection(
    source: &str,
    requested: Range<usize>,
    kind: SourceKind,
) -> Result<Option<Selection<'_>>, FormatRangeError> {
    let Some(text) = source.get(requested.clone()) else {
        return Err(FormatRangeError::InvalidRange {
            requested,
            source_len: source.len(),
        });
    };
    if text.is_empty() {
        return Ok(None);
    }
    if requested == (0..source.len())
        || matches!(kind, SourceKind::JsonStringify | SourceKind::PackageJson)
    {
        return Ok(Some(Selection::whole(source)));
    }
    Ok(select_value(source, trimmed(requested.start, text))?)
}

fn trimmed(start: usize, text: &str) -> Range<usize> {
    let content = text.trim_start_matches([' ', '\t', '\r', '\n', '\u{feff}']);
    if content.is_empty() {
        // Keep whitespace between values inside the enclosing container.
        return start..start + text.len();
    }
    let start = start + text.len() - content.len();
    start..start + content.trim_ascii_end().len()
}

fn select_value(source: &str, requested: Range<usize>) -> Result<Option<Selection<'_>>, Error> {
    use EventKind::*;

    // Values finish inside out. The first complete span covering both ends
    // is their smallest common value. Keep parsing to validate the suffix.
    let mut starts = Vec::new();
    let mut selected = None;
    let mut ignore = Ignore::default();
    let mut ignored = false;
    let result = parse(source, ParseOptions::JSONC, |event| {
        if selected.is_some() || ignored {
            return;
        }
        match ignore.observe(source, event) {
            Action::Format => {}
            Action::Skip => return,
            Action::Verbatim(first) => {
                ignored = first.span.start as usize <= requested.start
                    && requested.end <= event.span.end as usize;
                return;
            }
        }
        let start = match event.kind {
            ObjectStart | ArrayStart => {
                starts.push(event.span.start);
                return;
            }
            ObjectEnd | ArrayEnd => starts.pop().expect("matched closing delimiter"),
            Key | String | Integer | Number | True | False | Null => event.span.start,
            Comma | Colon | LineComment | BlockComment | Invalid => return,
        } as usize;
        let end = event.span.end as usize;
        if start <= requested.start && requested.end <= end {
            selected = Some(start..end);
        }
    });
    if let Err(error) = result {
        if starts.is_empty() && !ignore.in_value() && missing_value_at_eof(source, error) {
            return Ok(Some(Selection::whole(source)));
        }
        return Err(error);
    }
    if ignored {
        return Ok(None);
    }
    // File-level comments belong to the document, outside its root value.
    let range = selected.unwrap_or_else(|| trimmed(0, source));
    Ok(Some(Selection::value(source, range)))
}
