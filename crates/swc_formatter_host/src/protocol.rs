//! Shared formatter wire records. Use matching host and producer versions.
//! Documents use [`Doc::encode`](swc_next_formatter_core::Doc::encode) directly.

use std::{error::Error, fmt, ops::Range};

use swc_next_formatter_core::{DOCUMENT_FORMAT_VERSION, IndentStyle, LineEnding, PrintOptions};

// The host sends the fully resolved subset of packages/protocol/formatter.js
// encodePrintConfig. No omitted field can take a plugin-specific default.
const LAYOUT_HEADER: [u8; 8] = [1, 0, 0, 0, 15, 0, 0, 0];

/// Encode a version 1 print configuration with all four layout fields present.
pub fn encode_print_options(layout: PrintOptions) -> [u8; 13] {
    let mut bytes = [0; 13];
    bytes[..8].copy_from_slice(&LAYOUT_HEADER);
    bytes[8..10].copy_from_slice(&layout.line_width.to_le_bytes());
    bytes[10] = u8::from(layout.indent_style == IndentStyle::Space);
    bytes[11] = layout.indent_width.value();
    bytes[12] = match layout.line_ending {
        LineEnding::Lf => 0,
        LineEnding::CrLf => 1,
        LineEnding::Cr => 2,
    };
    bytes
}

/// Decode a complete host layout. Partial configurations belong to the caller
/// that resolves the defaults before sending the request.
pub fn decode_print_options(bytes: &[u8]) -> Option<PrintOptions> {
    let &[lo, hi, style, width, ending] = bytes.strip_prefix(&LAYOUT_HEADER)? else {
        return None;
    };
    Some(PrintOptions {
        line_width: u16::from_le_bytes([lo, hi]),
        indent_style: *[IndentStyle::Tab, IndentStyle::Space].get(usize::from(style))?,
        indent_width: width.try_into().ok()?,
        line_ending: *[LineEnding::Lf, LineEnding::CrLf, LineEnding::Cr]
            .get(usize::from(ending))?,
    })
}

/// A source diagnostic returned in an SWCE result. Offsets are UTF-8 bytes.
#[derive(Debug)]
pub struct SourceDiagnostic {
    pub range: Range<u32>,
    pub message: String,
}

impl SourceDiagnostic {
    pub fn new(range: Range<u32>, message: impl Into<String>) -> Self {
        Self {
            range,
            message: message.into(),
        }
    }

    /// Encode the diagnostic with the same version as the document transport.
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(16 + self.message.len());
        bytes.extend(b"SWCE");
        bytes.extend(DOCUMENT_FORMAT_VERSION.to_le_bytes());
        bytes.extend(self.range.start.to_le_bytes());
        bytes.extend(self.range.end.to_le_bytes());
        bytes.extend(self.message.as_bytes());
        bytes
    }

    /// Validate the frame and both source boundaries before exposing the span.
    pub fn decode(source: &str, bytes: &[u8]) -> Option<Self> {
        let body = bytes
            .strip_prefix(b"SWCE")?
            .strip_prefix(&DOCUMENT_FORMAT_VERSION.to_le_bytes())?;
        let (start, rest) = body.split_first_chunk::<4>()?;
        let (end, message) = rest.split_first_chunk::<4>()?;
        let range = u32::from_le_bytes(*start)..u32::from_le_bytes(*end);
        source.get(range.start as usize..range.end as usize)?;
        Some(Self::new(range, str::from_utf8(message).ok()?))
    }
}

impl fmt::Display for SourceDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} at {}..{}",
            self.message, self.range.start, self.range.end
        )
    }
}

impl Error for SourceDiagnostic {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout() {
        let options = PrintOptions {
            line_width: 300,
            indent_style: IndentStyle::Tab,
            indent_width: 4.try_into().unwrap(),
            line_ending: LineEnding::CrLf,
        };
        let bytes = encode_print_options(options);
        assert_eq!(decode_print_options(&bytes), Some(options));

        let mut partial = bytes;
        partial[4] = 7;
        assert_eq!(decode_print_options(&partial), None);
    }

    #[test]
    fn diagnostics() {
        let frame = SourceDiagnostic::new(0..2, "invalid").encode();
        let error = SourceDiagnostic::decode("λ", &frame).unwrap();
        assert_eq!(error.range, 0..2);
        assert_eq!(error.message, "invalid");

        assert!(SourceDiagnostic::decode("xλ", &frame).is_none());
        assert!(SourceDiagnostic::decode("x", &frame).is_none());
    }
}
