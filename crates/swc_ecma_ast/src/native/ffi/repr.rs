//! Internal representation access for the native AST and its handles.

mod uninit;

pub use uninit::UninitAst;

use std::{mem::size_of, ptr::NonNull, slice};

use swc_next_allocator::vec::{ArenaIndexVec, ArenaVec};

use crate::{
    Ast, AstUtf8, AstWtf8, Comment, ExtraDataId, NodeId, NodeKind, Span, SubRange,
    handle::SubRangeNode,
    native::{ExtraDataUnit, NodeData, ast_payload::NodePayload},
};

/// Returns the raw bounds of a list with unbranded handles.
#[inline]
pub fn sub_range_bounds<T: SubRangeNode>(range: SubRange<T>) -> (ExtraDataId, ExtraDataId) {
    (range.start, range.end)
}

/// Reconstructs a list with unbranded handles from its raw bounds.
///
/// # Safety
///
/// The bounds must identify a valid range of `T` in the AST that uses it.
#[inline]
pub unsafe fn sub_range_from_bounds<T: SubRangeNode>(
    start: ExtraDataId,
    end: ExtraDataId,
) -> SubRange<T> {
    SubRange::new(start, end)
}

#[inline]
pub fn utf8_to_raw(value: AstUtf8) -> u64 {
    value.raw()
}

#[inline]
pub fn wtf8_to_raw(value: AstWtf8) -> u64 {
    value.raw()
}

/// # Safety
///
/// The range must refer to valid UTF-8 in the AST where the handle will be used.
#[inline]
pub unsafe fn utf8_from_raw(raw: u64) -> AstUtf8 {
    AstUtf8::new(raw as u32, (raw >> 32) as u32)
}

/// # Safety
///
/// The range must refer to valid WTF-8 in the AST where the handle will be used.
#[inline]
pub unsafe fn wtf8_from_raw(raw: u64) -> AstWtf8 {
    AstWtf8::new(raw as u32, (raw >> 32) as u32)
}

/// The native columns, excluding the separately borrowed source text.
pub struct Tables<T> {
    pub spans: T,
    pub kinds: T,
    pub flags: T,
    pub payloads: T,
    pub extra: T,
    pub strings: T,
    pub comments: T,
}

#[inline]
pub fn export_tables<'a>(ast: &'a Ast<'_>) -> Tables<&'a [u8]> {
    const {
        assert!(size_of::<Span>() == 8);
        assert!(size_of::<NodeKind>() == 1);
        assert!(size_of::<Comment>() == 16);
        assert!(size_of::<NodePayload>() == 8);
        assert!(size_of::<ExtraDataUnit>() == 4);
    }

    let count = ast.node_count();
    // SAFETY: All columns consist of initialized bytes, including all bytes
    // of each payload and extra-data unit.
    unsafe {
        Tables {
            spans: bytes(slice::from_raw_parts(ast.nodes.span.as_ptr(), count)),
            kinds: bytes(slice::from_raw_parts(ast.nodes.kind.as_ptr(), count)),
            flags: slice::from_raw_parts(ast.nodes.flags.as_ptr(), count),
            payloads: bytes(slice::from_raw_parts(ast.nodes.data.as_ptr(), count)),
            extra: bytes(ast.extra_data.as_raw_slice()),
            strings: ast.strings.extra_bytes(),
            comments: bytes(ast.comments()),
        }
    }
}

/// Returns the raw buffer addresses, live byte lengths, and byte capacities.
#[inline]
pub fn export_buffers(ast: &Ast<'_>) -> Tables<(NonNull<u8>, usize, usize)> {
    let count = ast.node_count();
    let node_cap = ast.nodes.capacity();
    // SAFETY: Every table pointer is a valid allocation owned by the AST,
    // including dangling pointers for zero-capacity tables.
    unsafe {
        Tables {
            spans: (
                NonNull::new_unchecked(ast.nodes.span.as_ptr().cast()),
                count * size_of::<Span>(),
                node_cap * size_of::<Span>(),
            ),
            kinds: (
                NonNull::new_unchecked(ast.nodes.kind.as_ptr().cast()),
                count * size_of::<NodeKind>(),
                node_cap * size_of::<NodeKind>(),
            ),
            flags: (
                NonNull::new_unchecked(ast.nodes.flags.as_ptr().cast()),
                count,
                node_cap,
            ),
            payloads: (
                NonNull::new_unchecked(ast.nodes.data.as_ptr().cast()),
                count * size_of::<NodePayload>(),
                node_cap * size_of::<NodePayload>(),
            ),
            extra: (
                NonNull::new_unchecked(ast.extra_data.as_ptr().cast_mut().cast::<u8>()),
                ast.extra_data.len() * size_of::<ExtraDataUnit>(),
                ast.extra_data.capacity() * size_of::<ExtraDataUnit>(),
            ),
            strings: (
                NonNull::new_unchecked(ast.strings.extra_ptr().cast_mut()),
                ast.strings.extra_bytes().len(),
                ast.strings.extra_capacity(),
            ),
            comments: (
                NonNull::new_unchecked(ast.attached_comments.as_ptr().cast_mut().cast::<u8>()),
                size_of_val(ast.comments()),
                ast.attached_comments.capacity() * size_of::<Comment>(),
            ),
        }
    }
}

unsafe fn bytes<T>(values: &[T]) -> &[u8] {
    // SAFETY: The caller guarantees that all bytes in the slice are initialized.
    unsafe { slice::from_raw_parts(values.as_ptr().cast(), size_of_val(values)) }
}

/// Replaces the native columns, reusing available capacity.
///
/// # Safety
///
/// Each column must contain the complete, initialized native representation
/// with consistent lengths. The columns, root, and source metadata must
/// together preserve the invariants of [`Ast`], including across unwinds.
/// The input bytes must be disjoint from the AST's storage.
pub unsafe fn import_tables(ast: &mut Ast<'_>, tables: Tables<&[u8]>, root: NodeId) {
    let Tables {
        spans,
        kinds,
        flags,
        payloads,
        extra,
        strings,
        comments,
    } = tables;
    let count = kinds.len();
    let extra_count = extra.len() / size_of::<ExtraDataUnit>();
    let comment_count = comments.len() / size_of::<Comment>();
    let nodes =
        (count > ast.nodes.capacity()).then(|| NodeData::with_capacity_in(count, ast.allocator));
    let extra_data = (extra_count > ast.extra_data.capacity())
        .then(|| ArenaIndexVec::with_capacity_in(extra_count, ast.allocator));
    let attached_comments = (comment_count > ast.attached_comments.capacity())
        .then(|| ArenaVec::with_capacity_in(comment_count, ast.allocator));
    ast.strings.replace_extra_bytes(strings);
    if let Some(nodes) = nodes {
        ast.nodes = nodes;
    }
    if let Some(extra_data) = extra_data {
        ast.extra_data = extra_data;
    }
    if let Some(attached_comments) = attached_comments {
        ast.attached_comments = attached_comments;
    }

    // SAFETY: The caller guarantees valid, disjoint, consistently sized tables.
    unsafe {
        copy_table(spans, ast.nodes.span.as_ptr());
        copy_table(kinds, ast.nodes.kind.as_ptr());
        copy_table(flags, ast.nodes.flags.as_ptr());
        copy_table(payloads, ast.nodes.data.as_ptr());
        copy_table(extra, ast.extra_data.as_mut_ptr());
        copy_table(comments, ast.attached_comments.as_mut_ptr());
        ast.nodes.len = count as u32;
        ast.extra_data.set_len(extra_count);
        ast.attached_comments.set_len(comment_count);
    }
    ast.root = Some(root);
}

unsafe fn copy_table<T>(bytes: &[u8], target: *mut T) {
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), target.cast(), bytes.len()) }
}

#[inline]
pub fn root(ast: &Ast<'_>) -> Option<NodeId> {
    ast.root
}

/// # Safety
///
/// `root` must be a live root node in this AST.
#[inline]
pub unsafe fn set_root(ast: &mut Ast<'_>, root: NodeId) {
    ast.root = Some(root);
}

/// Addresses of the live kind-table pointer and length fields. These fields
/// remain in place while the AST is pinned, even when the table itself grows.
#[inline]
pub fn kind_slots(ast: &Ast<'_>) -> (*const NonNull<NodeKind>, *const u32) {
    (&raw const ast.nodes.kind, &raw const ast.nodes.len)
}

/// # Safety
///
/// `node` must be a live node in this AST.
#[inline]
pub unsafe fn node_kind_unchecked(ast: &Ast<'_>, node: NodeId) -> NodeKind {
    unsafe { *ast.nodes.kind_unchecked(node) }
}

/// # Safety
///
/// `node` must be a live node in this AST.
#[inline]
pub unsafe fn span(ast: &Ast<'_>, node: NodeId) -> Span {
    unsafe { *ast.nodes.span_unchecked(node) }
}

/// # Safety
///
/// `node` must be a live node in this AST.
#[inline]
pub unsafe fn set_span(ast: &mut Ast<'_>, node: NodeId, span: Span) {
    unsafe { *ast.nodes.span_mut_unchecked(node) = span }
}

/// # Safety
///
/// `slot` must be a live list slot in this AST.
#[inline]
pub unsafe fn read_list_slot(ast: &Ast<'_>, slot: ExtraDataId) -> u32 {
    unsafe { ast.extra_data.get_unchecked(slot).optional_node_id }
}

/// # Safety
///
/// `node` must be a live node whose payload stores extra data.
#[inline]
pub unsafe fn extra_data_start(ast: &Ast<'_>, node: NodeId) -> ExtraDataId {
    unsafe { ast.extra_data_start(node) }
}

/// # Safety
///
/// The value must be valid for the given list slot in this AST.
#[inline]
pub unsafe fn write_list_slot(ast: &mut Ast<'_>, slot: ExtraDataId, value: u32) {
    unsafe {
        *ast.extra_data.get_unchecked_mut(slot) = ExtraDataUnit::from_raw_node_id(value);
    }
}

/// # Safety
///
/// The value must be valid for the typed list being built in this AST.
#[inline]
pub unsafe fn push_list_slot(ast: &mut Ast<'_>, value: u32) {
    ast.extra_data.push(ExtraDataUnit::from_raw_node_id(value));
}

/// # Safety
///
/// The replacement must preserve all live handles and AST edges. The new
/// node must be unattached and last in the node table.
#[inline]
pub unsafe fn replace_node_data(ast: &mut Ast<'_>, old: NodeId, new: NodeId) {
    unsafe { ast.replace_node_data(old, new) }
}

/// # Safety
///
/// The comment must satisfy the source-span and ordering invariants of [`Ast`].
#[inline]
pub unsafe fn push_comment(ast: &mut Ast<'_>, comment: Comment) {
    ast.attached_comments.push(comment);
}

/// # Safety
///
/// `index` must identify a live comment in this AST.
#[inline]
pub unsafe fn set_comment_attachment(ast: &mut Ast<'_>, index: usize, offset: u32) {
    unsafe {
        ast.attached_comments.get_unchecked_mut(index).attached_to = offset;
    }
}
