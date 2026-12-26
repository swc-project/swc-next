//! Language-independent layout documents backed by a formatting arena.
//!
//! Experimental and unstable. APIs, document formats, and formatting output may
//! change without notice.
//!
//! [`Writer`] constructs balanced scopes and shared [`Fragment`]s. Finishing a
//! writer seals its document; the arena and borrowed text must remain alive
//! until the document has been printed or encoded.

#![deny(clippy::all)]
#![deny(unused)]

mod document;
mod number;
mod options;

use swc_next_simd::{cmp::SimdPartialOrd, u8x16};

pub use document::{
    ConditionTarget, CursorError, Doc, DocumentBufferError, FillEntry, FillSeparatorPolicy,
    FlatFragment, Fragment, GroupId, GroupRequest, GroupScope, IndentIfBreakOptions, IndentScope,
    LabelId, LineMode, LineOptions, NeutralFragment, PrintResult, RecordedGroup, Writer,
};
pub use number::format_number;
pub use options::{
    IndentStyle, IndentWidth, InvalidIndentWidth, LineEnding, PrintOptions, ProseWrap,
};

/// Measures displayed columns using Unicode string width in a non-CJK context.
///
/// Text instructions and layout probes use the complete supplied string,
/// including control characters and Unicode sequences. Explicit document line
/// instructions determine layout breaks independently of text width.
pub fn measure_text_width(source: &str) -> usize {
    if single_width_ascii(source) {
        source.len()
    } else {
        unicode_width::UnicodeWidthStr::width(source)
    }
}

#[inline]
fn single_width_ascii(source: &str) -> bool {
    if source.len() < 8 {
        source.bytes().all(single_width_byte)
    } else {
        first_mixed_block(source.as_bytes()).is_none()
    }
}

// A literal needs the first byte requiring a line split or Unicode width.
// Search only the first failing block. Everything before the byte is
// single-width ASCII, so the offset is a UTF-8 boundary.
#[inline]
fn first_special(source: &str) -> Option<usize> {
    let start = if source.len() < 8 {
        0
    } else {
        first_mixed_block(source.as_bytes())?
    };
    source.as_bytes()[start..]
        .iter()
        .position(|&byte| !single_width_byte(byte))
        .map(|offset| start + offset)
}

#[inline]
fn single_width_byte(byte: u8) -> bool {
    (0x20..=0x7f).contains(&byte)
}

// Keep the vector loop out of callers that emit short punctuation and identifiers.
#[inline(never)]
fn first_mixed_block(bytes: &[u8]) -> Option<usize> {
    fn single_width(block: &[u8; 16]) -> bool {
        let bytes = u8x16::from_array(*block);
        !(bytes.simd_lt(u8x16::splat(0x20)) | bytes.simd_gt(u8x16::splat(0x7f))).any()
    }

    // For 8..16 bytes, load the first and last eight into one vector.
    // Overlap is harmless because each byte only has to pass the same check.
    let Some(last) = bytes.last_chunk::<16>() else {
        let mut block = [0; 16];
        block[..8].copy_from_slice(&bytes[..8]);
        block[8..].copy_from_slice(&bytes[bytes.len() - 8..]);
        return (!single_width(&block)).then_some(0);
    };

    let (blocks, tail) = bytes.as_chunks::<16>();
    if let Some(index) = blocks.iter().position(|block| !single_width(block)) {
        return Some(index * 16);
    }
    (!tail.is_empty() && !single_width(last)).then_some(bytes.len() - 16)
}

/// Version of the serialized document buffer.
pub const DOCUMENT_FORMAT_VERSION: u32 = 0;
