//! Describe legal layouts with a [`Writer`]. The printer resolves groups,
//! line breaks and indentation using [`PrintOptions`]. A [`Doc`] borrows
//! its arena and any borrowed text until printing or encoding finishes.
//!
//! A [`line`](Writer::line) separates words with a space when a group fits
//! and starts a new line when it breaks. Place the break inside the
//! [`indent`](Writer::indent) scope to indent the continuation. The example
//! builds the equivalent of Prettier's `group(["label:", indent([line, "value"])])`.
//!
//! ```
//! use swc_next_allocator::Allocator;
//! use swc_next_formatter_core::{PrintOptions, Writer};
//!
//! let arena = Allocator::new();
//! let mut writer = Writer::new(&arena);
//! writer.group(false, |w| {
//!     w.text("label:");
//!     w.indent(|w| {
//!         w.line();
//!         w.text("value");
//!     });
//! });
//! let options = PrintOptions { line_width: 10, ..Default::default() };
//! assert_eq!(writer.finish().print(options), "label:\n  value");
//! ```
//!
//! See [`measure_text_width`] for how the printer counts text columns.
//!
//! The JavaScript adapter converts Prettier Docs to SWCD for [`Doc::decode`].
//! In the other direction the Prettier plugin reads [`Doc::encode`] output
//! and reconstructs the layout with Prettier builders. SWCD is internal.
//! Use matching encoders and decoders.

#![deny(clippy::all)]
#![deny(unused)]

mod document;
mod number;
mod options;

use swc_next_simd::{
    cmp::{SimdPartialEq, SimdPartialOrd},
    u8x16,
};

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
/// including control characters and Unicode sequences. A literal tab occupies
/// one column. Indentation instructions handle tab stops separately. Explicit
/// document line instructions determine layout breaks independently of width.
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

// Mark bytes that need line handling or Unicode measurement. ASCII control
// bytes other than CR and LF occupy one column in single-line text.
const SPECIAL_BYTES: [u8; 256] = {
    let mut table = [0; 256];
    table[b'\r' as usize] = 0x80;
    table[b'\n' as usize] = 0x80;
    let mut i = 0x80;
    while i < table.len() {
        table[i] = 0x80;
        i += 1;
    }
    table
};

#[inline]
fn single_width_byte(byte: u8) -> bool {
    SPECIAL_BYTES[usize::from(byte)] == 0
}

// Keep the vector loop out of callers that emit short punctuation and identifiers.
#[inline(never)]
fn first_mixed_block(bytes: &[u8]) -> Option<usize> {
    fn single_width(block: &[u8; 16]) -> bool {
        let bytes = u8x16::from_array(*block);
        if cfg!(any(
            all(
                target_arch = "aarch64",
                target_endian = "little",
                target_feature = "neon"
            ),
            all(target_arch = "wasm32", target_feature = "simd128"),
        )) {
            // Only CR and LF need their high bit set. A swizzle returns zero
            // for indices past the first 16 entries, preserving all other bytes.
            let breaks = u8x16::from_slice(&SPECIAL_BYTES).swizzle_dyn(bytes);
            return !(bytes | breaks).simd_gt(u8x16::splat(0x7f)).any();
        }
        !(bytes.simd_gt(u8x16::splat(0x7f))
            | bytes.simd_eq(u8x16::splat(b'\r'))
            | bytes.simd_eq(u8x16::splat(b'\n')))
        .any()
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
