use std::ops::Range;

use swc_next_formatter_core::{Doc, PrintOptions};

use crate::{DocumentProducer, FormatContext};

/// One replacement in the original source. Offsets are half-open UTF-8 byte offsets.
#[derive(Debug, PartialEq, Eq)]
pub struct FormatEdit {
    pub source_range: Range<usize>,
    pub replacement: String,
}

/// A language producer that can select a single replacement in its original input.
pub trait RangeDocumentProducer: DocumentProducer {
    type RangeError;

    /// Select complete syntax for a half-open UTF-8 byte range.
    fn produce_range<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        requested: Range<usize>,
        options: &Self::Options,
    ) -> Result<Option<RangeDocument<'a>>, Self::RangeError>;
}

/// A source range and its unprinted replacement, positioned on its original line.
pub struct RangeDocument<'a> {
    source_range: Range<usize>,
    document: Doc<'a>,
    line_prefix: &'a str,
    indent: &'a str,
}

impl<'a> RangeDocument<'a> {
    /// Use the original line prefix for width and its indentation for subsequent lines.
    pub fn new(
        source_range: Range<usize>,
        line_prefix: &'a str,
        indent: &'a str,
        document: Doc<'a>,
    ) -> Self {
        Self {
            source_range,
            document,
            line_prefix,
            indent,
        }
    }

    pub fn source_range(&self) -> Range<usize> {
        self.source_range.clone()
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
