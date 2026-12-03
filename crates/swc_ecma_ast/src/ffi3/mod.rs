//! Delta AST deserialization for the lazy ESTree FFI3 transport.
//!
//! For internal SWC Next use only. These APIs and formats do not follow semver.

use std::{mem::align_of, ops::Deref, ptr::NonNull, slice};

use swc_next_allocator::{
    Allocator,
    vec::{ArenaIndexVec, ArenaVec},
};

use crate::{
    Ast, AstCtx, Lang, NodeId, SourceType, Span,
    ffi::ast::DeserializeError,
};

const HEADER_SIZE: usize = 40;
const SPAN_SIZE: usize = 8;
const NODE_FLAGS_SIZE: usize = 1;
const NODE_PAYLOAD_SIZE: usize = 8;
const EXTRA_DATA_SIZE: usize = 4;
const FLAG_LANG_SHIFT: u32 = 2;

#[inline]
fn align_to_eight(value: usize) -> usize {
    (value + 7) & !7
}

#[inline]
fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

/// Read-only AST backed by borrowed parser/delta FFI3 buffers.
pub struct BorrowedAst<'a> {
    ast: AstCtx<'a>,
}

impl<'a> Deref for BorrowedAst<'a> {
    type Target = AstCtx<'a>;

    fn deref(&self) -> &Self::Target {
        &self.ast
    }
}

/// Reconstruct an AST from an unmodified parser `base` buffer, its UTF-8 `source`
/// bytes, and a compact incremental `delta` buffer produced by the lazy encoder.
///
/// # Safety
///
/// `base`, `source`, and `delta` must come from the matching parser and lazy encoder,
/// contain valid UTF-8 source bytes and valid AST handles, and remain immutable for
/// the lifetime of the returned `BorrowedAst`.
#[cfg(target_endian = "little")]
#[inline]
pub unsafe fn deserialize_delta<'a>(
    base: &'a [u8],
    source: &'a [u8],
    delta: &'a [u8],
    allocator: &'a Allocator,
) -> Result<BorrowedAst<'a>, DeserializeError> {
    let base_node_count = read_u32(base, 0) as usize;
    let base_extra_count = read_u32(base, 4) as usize;
    let base_pool_len = read_u32(base, 8) as usize;
    let base_spans = HEADER_SIZE;
    let base_kinds = base_spans + base_node_count * SPAN_SIZE;
    let base_flags = base_kinds + base_node_count;
    let base_payloads = align_to_eight(base_flags + base_node_count * NODE_FLAGS_SIZE);
    let base_extra = base_payloads + base_node_count * NODE_PAYLOAD_SIZE;
    let base_strings = base_extra + base_extra_count * EXTRA_DATA_SIZE;

    let patch_count = read_u32(delta, 0) as usize;
    let append_node_count = read_u32(delta, 4) as usize;
    let append_extra_count = read_u32(delta, 8) as usize;
    let append_string_len = read_u32(delta, 12) as usize;
    let root = read_u32(delta, 16) as usize;
    let flags = read_u32(delta, 20);

    let patch_off = 32;
    let append_spans_off = patch_off + patch_count * 8;
    let append_kinds_off = append_spans_off + append_node_count * SPAN_SIZE;
    let append_flags_off = append_kinds_off + append_node_count;
    let append_payloads_off = append_flags_off + append_node_count * NODE_FLAGS_SIZE;
    let append_extra_off = append_payloads_off + append_node_count * NODE_PAYLOAD_SIZE;
    let append_strings_off = append_extra_off + append_extra_count * EXTRA_DATA_SIZE;

    let base_pool = &base[base_strings..base_strings + base_pool_len];
    let append_strings = &delta[append_strings_off..append_strings_off + append_string_len];

    // SAFETY: Caller guarantees valid UTF-8 source bytes and matching table layouts.
    unsafe {
        let source_str = std::str::from_utf8_unchecked(source);
        let mut ast = Ast::new(source_str, allocator);

        if patch_count == 0
            && append_node_count == 0
            && append_extra_count == 0
            && base
                .as_ptr()
                .add(base_spans)
                .addr()
                .is_multiple_of(align_of::<Span>())
            && base.as_ptr().add(base_payloads).addr().is_multiple_of(8)
            && base.as_ptr().add(base_extra).addr().is_multiple_of(4)
        {
            ast.nodes.span = NonNull::new_unchecked(base.as_ptr().add(base_spans).cast_mut().cast());
            ast.nodes.kind = NonNull::new_unchecked(base.as_ptr().add(base_kinds).cast_mut().cast());
            ast.nodes.flags = NonNull::new_unchecked(base.as_ptr().add(base_flags).cast_mut());
            ast.nodes.data =
                NonNull::new_unchecked(base.as_ptr().add(base_payloads).cast_mut().cast());
            ast.nodes.len = base_node_count as u32;
            ast.nodes.cap = base_node_count as u32;
            ast.extra_data = ArenaIndexVec::from_vec(ArenaVec::from_borrowed_slice_in(
                slice::from_raw_parts(base.as_ptr().add(base_extra).cast(), base_extra_count),
                allocator,
            ));
        } else {
            let total_nodes = base_node_count + append_node_count;
            let total_extra = base_extra_count + append_extra_count;
            ast.reserve(total_nodes, total_extra);

            std::ptr::copy_nonoverlapping(
                base.as_ptr().add(base_spans),
                ast.nodes.span.as_ptr().cast::<u8>(),
                base_node_count * SPAN_SIZE,
            );
            std::ptr::copy_nonoverlapping(
                base.as_ptr().add(base_kinds),
                ast.nodes.kind.as_ptr().cast::<u8>(),
                base_node_count,
            );
            std::ptr::copy_nonoverlapping(
                base.as_ptr().add(base_flags),
                ast.nodes.flags.as_ptr(),
                base_node_count * NODE_FLAGS_SIZE,
            );
            std::ptr::copy_nonoverlapping(
                base.as_ptr().add(base_payloads),
                ast.nodes.data.as_ptr().cast::<u8>(),
                base_node_count * NODE_PAYLOAD_SIZE,
            );
            std::ptr::copy_nonoverlapping(
                base.as_ptr().add(base_extra),
                ast.extra_data.as_mut_ptr().cast::<u8>(),
                base_extra_count * EXTRA_DATA_SIZE,
            );

            if append_node_count > 0 {
                std::ptr::copy_nonoverlapping(
                    delta.as_ptr().add(append_spans_off),
                    ast.nodes.span.as_ptr().add(base_node_count).cast::<u8>(),
                    append_node_count * SPAN_SIZE,
                );
                std::ptr::copy_nonoverlapping(
                    delta.as_ptr().add(append_kinds_off),
                    ast.nodes.kind.as_ptr().add(base_node_count).cast::<u8>(),
                    append_node_count,
                );
                std::ptr::copy_nonoverlapping(
                    delta.as_ptr().add(append_flags_off),
                    ast.nodes.flags.as_ptr().add(base_node_count),
                    append_node_count * NODE_FLAGS_SIZE,
                );
                std::ptr::copy_nonoverlapping(
                    delta.as_ptr().add(append_payloads_off),
                    ast.nodes.data.as_ptr().add(base_node_count).cast::<u8>(),
                    append_node_count * NODE_PAYLOAD_SIZE,
                );
            }
            if append_extra_count > 0 {
                std::ptr::copy_nonoverlapping(
                    delta.as_ptr().add(append_extra_off),
                    ast.extra_data.as_mut_ptr().add(base_extra_count).cast::<u8>(),
                    append_extra_count * EXTRA_DATA_SIZE,
                );
            }

            ast.nodes.len = total_nodes as u32;
            ast.extra_data.set_len(total_extra);

            for i in 0..patch_count {
                let orig_id = read_u32(delta, patch_off + i * 8) as usize;
                let src_slot = read_u32(delta, patch_off + i * 8 + 4) as usize;
                let src_id = base_node_count + src_slot;
                *ast.nodes.span.as_ptr().add(orig_id) = *ast.nodes.span.as_ptr().add(src_id);
                *ast.nodes.kind.as_ptr().add(orig_id) = *ast.nodes.kind.as_ptr().add(src_id);
                *ast.nodes.flags.as_ptr().add(orig_id) = *ast.nodes.flags.as_ptr().add(src_id);
                *ast.nodes.data.as_ptr().add(orig_id) = *ast.nodes.data.as_ptr().add(src_id);
            }
        }

        ast.strings.borrow_extra_with(base_pool, append_strings);
        ast.root = Some(NodeId::from_usize(root));
        ast.source_type = std::mem::transmute::<u8, SourceType>((flags & 3) as u8);
        ast.lang = std::mem::transmute::<u8, Lang>(((flags >> FLAG_LANG_SHIFT) & 7) as u8);
        Ok(BorrowedAst { ast: ast.into() })
    }
}
