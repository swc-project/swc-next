use std::{error::Error, fmt, range::Range};

use swc_next_allocator::Allocator;
use swc_next_formatter_core::{Doc, PrintOptions, Writer};

use crate::{DocumentProducer, FormatContext};

/// An invalid UTF-8 selection or a language-specific formatting failure.
#[derive(Debug)]
pub enum FormatRangeError<E> {
    /// The source exceeds [`u32::MAX`] bytes or the range has invalid UTF-8 boundaries.
    InvalidRange {
        requested: Range<u32>,
        // Even an input too large for a source offset must report its actual length.
        source_len: usize,
    },
    /// Formatting failed after the source range was validated.
    Format(E),
}

impl<E: fmt::Display> fmt::Display for FormatRangeError<E> {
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

impl<E: Error + 'static> Error for FormatRangeError<E> {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidRange { .. } => None,
            Self::Format(error) => Some(error),
        }
    }
}

impl<E> From<E> for FormatRangeError<E> {
    fn from(error: E) -> Self {
        Self::Format(error)
    }
}

/// Validate both byte boundaries, including those of an empty selection.
/// The entire input must be addressable because producers can expand a selection.
pub fn selected_text<E>(source: &str, requested: Range<u32>) -> Result<&str, FormatRangeError<E>> {
    if source.len() <= u32::MAX as usize
        && let Some(text) = source.get(requested.start as usize..requested.end as usize)
    {
        return Ok(text);
    }
    Err(FormatRangeError::InvalidRange {
        requested,
        source_len: source.len(),
    })
}

/// One replacement in the original source. Offsets are half-open UTF-8 byte offsets.
#[derive(Debug, PartialEq, Eq)]
pub struct FormatEdit {
    pub source_range: Range<u32>,
    pub replacement: String,
}

impl FormatEdit {
    /// Borrow the text that this edit replaces in the original source.
    pub fn original_text<'a>(&self, source: &'a str) -> &'a str {
        let Range { start, end } = self.source_range;
        &source[start as usize..end as usize]
    }

    /// Replace the selected bytes in the original source.
    pub fn apply_to(&self, source: &mut String) {
        let Range { start, end } = self.source_range;
        source.replace_range(start as usize..end as usize, &self.replacement);
    }
}

/// A language producer that can select a single replacement in its original input.
pub trait RangeDocumentProducer: DocumentProducer {
    type RangeError;

    /// Select complete syntax for a half-open UTF-8 byte range.
    fn produce_range<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        requested: Range<u32>,
        options: &Self::Options,
    ) -> Result<Option<RangeDocument<'a>>, Self::RangeError>;
}

/// A source range and its unprinted replacement, positioned on its original line.
pub struct RangeDocument<'a> {
    source_range: Range<u32>,
    document: Doc<'a>,
    line_prefix: &'a str,
    indent: &'a str,
}

impl<'a> RangeDocument<'a> {
    /// Use the original line prefix for width and its indentation for subsequent lines.
    pub fn new(
        source_range: impl Into<Range<u32>>,
        line_prefix: &'a str,
        indent: &'a str,
        document: Doc<'a>,
    ) -> Self {
        Self {
            source_range: source_range.into(),
            document,
            line_prefix,
            indent,
        }
    }

    /// Replace the entire validated source. The producer supplies a document
    /// without the file BOM, which belongs to the replacement.
    pub fn whole(allocator: &'a Allocator, source: &str, mut document: Doc<'a>) -> Self {
        let end = u32::try_from(source.len()).expect("range source must fit in u32");
        if source.starts_with('\u{feff}') {
            let mut writer = Writer::new(allocator);
            writer.text("\u{feff}");
            writer.write_doc(&document);
            document = writer.finish();
        }
        Self::new(0..end, "", "", document)
    }

    /// Position a validated range on a CR- or LF-delimited line. Keep the
    /// prefix for width, using only leading spaces and tabs after any BOM
    /// to indent continuation lines.
    pub fn from_source_line(
        source: &'a str,
        range: impl Into<Range<u32>>,
        document: Doc<'a>,
    ) -> Self {
        let range = range.into();
        let prefix = source[..range.start as usize]
            .rsplit(['\r', '\n'])
            .next()
            .unwrap();
        let line = prefix.trim_start_matches('\u{feff}');
        let indent = &line[..line.len() - line.trim_start_matches([' ', '\t']).len()];
        Self::new(range, prefix, indent, document)
    }

    pub fn source_range(&self) -> Range<u32> {
        self.source_range
    }

    /// Include a tabbed indentation in the edit when the language owns the
    /// entire gap before the selection. A line containing other text keeps
    /// its original prefix. The printer resolves tab stops from the Doc.
    pub fn with_leading_indent(self, allocator: &'a Allocator, source: &str) -> Self {
        let indent = self.indent;
        if !indent.contains('\t') || indent != self.line_prefix {
            return self;
        }
        // Spaces after the last tab are fixed alignment, including when
        // the rest of the indentation prints with tabs.
        let prefix = indent.trim_end_matches(' ');
        if !prefix.bytes().all(|byte| matches!(byte, b' ' | b'\t')) {
            return self;
        }
        let Range { start, end } = self.source_range;
        let Some(before) = source
            .get(..start as usize)
            .and_then(|s| s.strip_suffix(indent))
        else {
            return self;
        };
        if before.is_empty() {
            return Self::new(0..end, "", "", self.document);
        }
        // A line break emits indentation on the first selected line. Keep
        // CRLF together and preserve any trailing spaces on the previous line.
        let Some(previous) = before
            .strip_suffix("\r\n")
            .or_else(|| before.strip_suffix(['\r', '\n']))
        else {
            return self;
        };
        let mut writer = Writer::new(allocator);
        writer.absolute_indent_prefix(prefix, |w| {
            w.align_spaces(indent.len() - prefix.len(), |w| {
                w.literal_line_with_indent();
                w.write_doc(&self.document);
            });
        });
        Self::new(previous.len() as u32..end, "", "", writer.finish())
    }

    /// Transform the selected Doc while retaining its original range and line context.
    pub fn try_map_document<E>(
        mut self,
        map: impl FnOnce(Doc<'a>) -> Result<Doc<'a>, E>,
    ) -> Result<Self, E> {
        self.document = map(self.document)?;
        Ok(self)
    }

    /// Take the replacement Doc for a host that supplies the surrounding indentation.
    pub fn into_document(self) -> Doc<'a> {
        self.document
    }

    /// Print the replacement using the Rust host.
    pub fn print(self, options: PrintOptions) -> String {
        // A block at column zero already is the complete replacement. Its
        // embedded documents can carry their own cursor markers.
        if self.line_prefix.is_empty() && self.indent.is_empty() {
            return self.document.print(options);
        }
        self.document
            .print_with_line_prefix(self.line_prefix, self.indent, options)
            .expect("language range documents contain no cursor markers")
    }
}
