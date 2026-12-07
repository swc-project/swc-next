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
mod options;

use swc_next_simd::fearless_simd::Simd;
use swc_next_simd::search::{ByteSearch, ByteVector, load, scan};

pub use document::{
    ConditionTarget, CursorError, Doc, DocumentBufferError, FillEntry, FillSeparatorPolicy,
    FlatFragment, Fragment, GroupId, GroupRequest, GroupScope, IndentIfBreakOptions, IndentScope,
    LabelId, LineMode, LineOptions, NeutralFragment, PrintResult, RecordedGroup, Writer,
};
pub use options::{IndentStyle, IndentWidth, InvalidIndentWidth, LineEnding, PrintOptions};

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
    if source.len() < 16 {
        source.bytes().all(is_single_width_ascii)
    } else {
        single_width_ascii_blocks(source)
    }
}

#[inline]
fn is_single_width_ascii(byte: u8) -> bool {
    (0x20..=0x7f).contains(&byte)
}

// Keep the vector loop out of callers that emit short punctuation and identifiers.
#[inline(never)]
fn single_width_ascii_blocks(source: &str) -> bool {
    let offset = scan(source.as_bytes(), NotSingleWidthAscii);
    source.as_bytes()[offset..]
        .iter()
        .all(|&byte| is_single_width_ascii(byte))
}

/// Control characters and non-ASCII bytes.
#[derive(Clone, Copy)]
struct NotSingleWidthAscii;

impl ByteSearch for NotSingleWidthAscii {
    #[inline(always)]
    fn lanes<S: Simd, V: ByteVector<S>>(self, simd: S, bytes: &[u8]) -> V::Mask {
        let bytes = load::<S, V>(simd, bytes);
        bytes.simd_lt(0x20) | bytes.simd_gt(0x7f)
    }
}

/// Version of the serialized document buffer.
pub const DOCUMENT_FORMAT_VERSION: u32 = 0;
