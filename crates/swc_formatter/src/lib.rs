//! Format source files or turn a selection into a single [`FormatEdit`].
//!
//! Use the language module's `format` function for a complete file. For a
//! selection, pass the **complete source** and a half-open UTF-8 byte range to
//! `format_range`. The returned edit can extend beyond the requested bytes.
//! See [`js::format_range`] for an example of applying an edit.
//!
//! ```
//! use swc_next_formatter::js;
//!
//! let output = js::format("const answer=42", Default::default(), js::FormatOptions::prettier())?;
//! assert_eq!(output, "const answer = 42;\n");
//! # Ok::<(), js::FormatError>(())
//! ```
//!
//! File pragmas such as `@format` and `@noformat` belong to the caller. Check
//! the original file before formatting and insert pragmas only on whole-file
//! writes. Local `prettier-ignore` directives still apply.
//!
//! [`BuiltinFormatters`] handles embedded languages. Use a language's
//! `format_with_dispatcher` entry point where available to supply a custom host.
//!
//! Enable `serde` for camelCase configuration input or `bridge` for the
//! internal binary transport. These experimental APIs and document formats
//! can change. Keep wrappers and bindings in sync.

use swc_next_formatter_core::{Doc, InvalidIndentWidth, PrintOptions};
use swc_next_formatter_host::RangeDocument;

mod builtins;
pub mod css;
pub mod js;
pub mod json;
pub mod markdown;
pub mod markup;
pub use swc_next_formatter_graphql as graphql;
pub use swc_next_formatter_toml as toml;
pub use swc_next_formatter_yaml as yaml;

pub use builtins::BuiltinFormatters;

pub use swc_next_formatter_host::FormatEdit;

fn printed_edit(source: &str, doc: RangeDocument<'_>, options: PrintOptions) -> Option<FormatEdit> {
    let edit = FormatEdit {
        source_range: doc.source_range(),
        replacement: doc.print(options),
    };
    (edit.original_text(source) != edit.replacement).then_some(edit)
}

fn print_source_document(source: &str, document: Doc<'_>, options: PrintOptions) -> String {
    // Small spacing changes can otherwise double the returned string's capacity.
    let capacity = source.len().saturating_add(source.len() / 16 + 1);
    print_source_document_with_capacity(source, document, options, capacity)
}

fn print_source_document_with_capacity(
    source: &str,
    document: Doc<'_>,
    options: PrintOptions,
    capacity: usize,
) -> String {
    let mut output = document.print_with_capacity(options, capacity);
    if source.starts_with('\u{feff}') {
        output.insert(0, '\u{feff}');
    }
    output
}

/// Partial layout settings. Convert with [`PrintOptions::try_from`] to validate
/// the indentation width and fill in the printer defaults.
#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(default, rename_all = "camelCase", deny_unknown_fields)
)]
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct PrintConfig {
    /// Maximum line width.
    ///
    /// @default 80
    pub line_width: Option<u16>,
    /// Indentation style.
    ///
    /// @default "space"
    pub indent_style: Option<IndentStyle>,
    /// Indentation width in the inclusive range `0..=64`.
    ///
    /// @default 2
    pub indent_width: Option<u8>,
    /// Output line ending.
    ///
    /// @default "lf"
    pub line_ending: Option<LineEnding>,
}

impl PrintConfig {
    fn resolve(self, defaults: PrintOptions) -> Result<PrintOptions, InvalidIndentWidth> {
        Ok(PrintOptions {
            line_width: self.line_width.unwrap_or(defaults.line_width),
            indent_style: self
                .indent_style
                .map(Into::into)
                .unwrap_or(defaults.indent_style),
            indent_width: self
                .indent_width
                .map(TryInto::try_into)
                .transpose()?
                .unwrap_or(defaults.indent_width),
            line_ending: self
                .line_ending
                .map(Into::into)
                .unwrap_or(defaults.line_ending),
        })
    }
}

impl TryFrom<PrintConfig> for PrintOptions {
    type Error = InvalidIndentWidth;

    fn try_from(options: PrintConfig) -> Result<Self, Self::Error> {
        options.resolve(Self::default())
    }
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum IndentStyle {
    Tab,
    Space,
}

impl From<IndentStyle> for swc_next_formatter_core::IndentStyle {
    fn from(value: IndentStyle) -> Self {
        match value {
            IndentStyle::Tab => Self::Tab,
            IndentStyle::Space => Self::Space,
        }
    }
}

#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum LineEnding {
    Lf,
    CrLf,
    Cr,
}

impl From<LineEnding> for swc_next_formatter_core::LineEnding {
    fn from(value: LineEnding) -> Self {
        match value {
            LineEnding::Lf => Self::Lf,
            LineEnding::CrLf => Self::CrLf,
            LineEnding::Cr => Self::Cr,
        }
    }
}

/// Binary document transport and conversions between Rust byte ranges and
/// JavaScript UTF-16 selections.
#[cfg(feature = "bridge")]
pub mod bridge {
    use std::range::Range;
    use swc_next_bridge::{BridgeDecodeOptional, BridgeEncode, bridge};
    use swc_next_formatter_core::{DOCUMENT_FORMAT_VERSION, Doc, PrintOptions};
    use swc_next_formatter_host::FormatSession;

    use super::{IndentStyle, LineEnding, PrintConfig};

    /// Internal document result. Syntax failures are transported separately from documents.
    pub enum FormatDocOutput {
        Document(Vec<u8>),
        Error {
            start: u32,
            end: u32,
            message: String,
        },
    }

    #[bridge]
    impl BridgeEncode for FormatDocOutput {
        type Wire = Vec<u8>;

        fn encode(self) -> Self::Wire {
            match self {
                Self::Document(document) => document,
                Self::Error {
                    start,
                    end,
                    message,
                } => {
                    let mut output = b"SWCE".to_vec();
                    output.extend(DOCUMENT_FORMAT_VERSION.to_le_bytes());
                    output.extend(start.to_le_bytes());
                    output.extend(end.to_le_bytes());
                    output.extend(message.as_bytes());
                    output
                }
            }
        }
    }

    /// Convert a JavaScript selection to UTF-8, including any touched surrogate pair.
    pub fn utf8_range(source: &str, range: impl Into<Range<u32>>) -> Result<Range<u32>, String> {
        let range = range.into();
        if source.len() > u32::MAX as usize {
            return Err("source is too large for 32-bit byte offsets".into());
        }
        if range.start > range.end {
            return Err("range start exceeds range end".into());
        }
        // Each remaining UTF-16 unit needs at least one byte. Count that
        // many bytes at once, completing the last scalar before continuing.
        let mut byte = 0;
        let mut units = 0;
        let mut advance = |target: u32| -> Result<(u32, bool), String> {
            while units < target {
                let remaining = (target - units) as usize;
                if remaining > source.len() - byte {
                    return Err("range end exceeds UTF-16 source length".into());
                }
                let next = source.ceil_char_boundary(byte + remaining);
                units += utf16_len(&source[byte..next]);
                byte = next;
            }
            Ok((byte as u32, units > target))
        };

        // Only a four-byte scalar can overshoot a target, when it lies
        // between the surrogates. Round the start down and the end up.
        let (mut start, split_pair) = advance(range.start)?;
        if split_pair {
            start -= 4;
        }
        let end = if range.is_empty() {
            start
        } else {
            advance(range.end)?.0
        };
        Ok(Range { start, end })
    }

    fn utf16_len(text: &str) -> u32 {
        let mut units = 0;
        for bytes in text.as_bytes().chunks(128) {
            if bytes.is_ascii() {
                units += bytes.len() as u32;
                continue;
            }
            // Count each scalar at its leading byte. A four-byte scalar
            // starting at the last byte adds two units, so even a split
            // scalar keeps the chunk sum at or below 129.
            let count: u8 = bytes
                .iter()
                .map(|&b| u8::from(!matches!(b, 0x80..=0xbf)) + u8::from(b >= 0xf0))
                .sum();
            units += u32::from(count);
        }
        units
    }

    /// Encode the actual replacement bounds for a JavaScript range document.
    pub fn utf16_range_record(source: &str, range: impl Into<Range<u32>>) -> [u8; 8] {
        let range = range.into();
        let start = utf16_len(&source[..range.start as usize]);
        let end = start + utf16_len(&source[range.start as usize..range.end as usize]);
        let mut record = [0; 8];
        record[..4].copy_from_slice(&start.to_le_bytes());
        record[4..].copy_from_slice(&end.to_le_bytes());
        record
    }

    /// Print a versioned document using language-independent layout options.
    pub fn print_doc(bytes: &[u8], options: Option<PrintConfig>) -> Result<String, String> {
        with_decoded_doc(
            bytes,
            options,
            |document, layout| Ok(document.print(layout)),
        )
    }

    /// Print a decoded replacement at its original column and indentation.
    pub fn print_range_doc(
        bytes: &[u8],
        line_prefix: &str,
        indent: &str,
        options: Option<PrintConfig>,
    ) -> Result<String, String> {
        with_decoded_doc(bytes, options, |document, layout| {
            Ok(document.print_with_line_prefix(line_prefix, indent, layout))
        })
    }

    /// Print a versioned document and encode its emitted cursor markers.
    pub fn print_doc_with_cursor(
        bytes: &[u8],
        options: Option<PrintConfig>,
    ) -> Result<Vec<u8>, String> {
        let result = with_decoded_doc(bytes, options, |document, layout| {
            document
                .print_with_cursor(layout)
                .map_err(|error| error.to_string())
        })?;
        encode_print_result(result)
    }

    fn with_decoded_doc<T>(
        bytes: &[u8],
        options: Option<PrintConfig>,
        print: impl FnOnce(Doc<'_>, PrintOptions) -> Result<T, String>,
    ) -> Result<T, String> {
        let layout = PrintOptions::try_from(options.unwrap_or_default())
            .map_err(|error| error.to_string())?;
        let session = FormatSession::new(layout);
        let document = session.decode(bytes).map_err(|error| error.to_string())?;
        print(document, layout)
    }

    fn encode_print_result(
        result: swc_next_formatter_core::PrintResult,
    ) -> Result<Vec<u8>, String> {
        let mut output = Vec::with_capacity(result.text.len() + 9);
        if let Some(range) = result.cursor_range {
            let start = u32::try_from(range.start).map_err(|error| error.to_string())?;
            let end = u32::try_from(range.end).map_err(|error| error.to_string())?;
            output.push(1);
            output.extend(start.to_le_bytes());
            output.extend(end.to_le_bytes());
        } else {
            output.push(0);
        }
        output.extend(result.text.into_bytes());
        Ok(output)
    }

    #[bridge]
    impl BridgeDecodeOptional for PrintConfig {
        type Wire = Vec<u8>;

        fn decode_optional(bytes: Self::Wire) -> Option<Option<Self>> {
            if bytes.is_empty() {
                return Some(None);
            }
            Some(Some(decode_layout(&bytes, 0xf)?.1))
        }
    }

    // Version u32, presence mask u32, line width u16, style, indent width, ending.
    pub(crate) fn decode_layout(bytes: &[u8], known_mask: u32) -> Option<(u32, PrintConfig)> {
        let &[1, 0, 0, 0, a, b, c, d, lo, hi, style, width, ending] = bytes else {
            return None;
        };
        let mask = u32::from_le_bytes([a, b, c, d]);
        if mask & !known_mask != 0 || width > 64 {
            return None;
        }
        let line_width = u16::from_le_bytes([lo, hi]);
        if mask & 1 == 0 && line_width != 0 {
            return None;
        }
        let indent_width = if mask & 4 != 0 {
            Some(width)
        } else {
            if width != 0 {
                return None;
            }
            None
        };
        Some((
            mask,
            PrintConfig {
                line_width: (mask & 1 != 0).then_some(line_width),
                indent_style: field(mask, 1, style, &[IndentStyle::Tab, IndentStyle::Space])?,
                indent_width,
                line_ending: field(
                    mask,
                    3,
                    ending,
                    &[LineEnding::Lf, LineEnding::CrLf, LineEnding::Cr],
                )?,
            },
        ))
    }

    pub(crate) fn field<T: Copy>(
        mask: u32,
        index: u32,
        value: u8,
        values: &[T],
    ) -> Option<Option<T>> {
        if mask & (1 << index) == 0 {
            return (value == 0).then_some(None);
        }
        Some(Some(*values.get(usize::from(value))?))
    }

    #[cfg(test)]
    mod tests {
        use super::{PrintConfig, print_doc, utf8_range, utf16_range_record};
        use swc_next_bridge::BridgeDecodeOptional;
        use swc_next_formatter_core::{IndentStyle, LineEnding, PrintOptions};

        fn options(bytes: &[u8]) -> Option<PrintOptions> {
            let config = PrintConfig::decode_optional(bytes.to_vec())?.unwrap_or_default();
            config.try_into().ok()
        }

        #[test]
        fn range_offsets() {
            let source = "aλ😀z";
            let first = utf8_range(source, 2..3).unwrap();
            assert_eq!(first, (3..7).into());

            let second = utf8_range(source, 3..4).unwrap();
            assert_eq!(second, first);
            assert_eq!(utf16_range_record(source, second), [2, 0, 0, 0, 4, 0, 0, 0]);

            let caret = utf8_range(source, 3..3).unwrap();
            assert_eq!(caret, (3..3).into());

            let tail = utf8_range(source, 4..5).unwrap();
            assert_eq!(tail, (7..8).into());

            assert!(utf8_range(source, 5..6).is_err());
        }

        #[test]
        fn print_options() {
            let configured = options(&[1, 0, 0, 0, 15, 0, 0, 0, 100, 0, 0, 4, 1]).unwrap();
            assert_eq!(configured.line_width, 100);
            assert_eq!(configured.indent_style, IndentStyle::Tab);
            assert_eq!(configured.indent_width.value(), 4);
            assert_eq!(configured.line_ending, LineEnding::CrLf);

            let omitted = options(&[]).unwrap();
            assert_eq!(omitted, PrintOptions::default());

            let defaults = options(&[1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]).unwrap();
            assert_eq!(defaults, PrintOptions::default());

            assert!(options(&[1, 0, 0, 0, 16, 0, 0, 0, 0, 0, 0, 0, 0]).is_none());

            assert!(options(&[1, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 65, 0]).is_none());

            assert!(options(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]).is_none());

            assert!(options(&[1, 0, 0, 0, 2, 0, 0, 0, 0, 0, 2, 0, 0]).is_none());

            assert!(options(&[1, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 3]).is_none());

            assert!(options(&[1]).is_none());
        }

        #[test]
        fn print_buffer() {
            let doc = b"SWCD\0\0\0\0\x01\0\0\0\x01\0\0\0\x09\0\0\0\0\0\0\0\0\x01\0\0\0x";
            assert_eq!(print_doc(doc, None).unwrap(), "x");
            assert!(print_doc(b"invalid", None).is_err());
        }
    }
}
