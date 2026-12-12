//! Low-level AST operations for the provider's Wasm exports.

use std::ptr::NonNull;

use crate::{Ast, Comment, ExtraDataId, ExtraDataUnit, NodeId, NodeKind, Span};

#[inline]
pub fn root(ast: &Ast<'_>) -> NodeId {
    ast.root_node_id()
}

/// # Safety
///
/// `root` must be a live root node in this AST.
#[inline]
pub unsafe fn set_root(ast: &mut Ast<'_>, root: NodeId) {
    ast.root = Some(root);
}

/// Addresses of the live kind-table pointer and length fields. These fields
/// stay in place while the AST is boxed, even when the table itself grows.
#[inline]
pub fn kind_slots(ast: &Ast<'_>) -> (*const NonNull<NodeKind>, *const u32) {
    (&raw const ast.nodes.kind, &raw const ast.nodes.len)
}

/// # Safety
///
/// `node` must be a live node in this AST.
#[inline]
pub unsafe fn node_kind_unchecked(ast: &Ast<'_>, node: NodeId) -> NodeKind {
    unsafe { ast.node_kind_unchecked(node) }
}

/// # Safety
///
/// `node` must be a live node in this AST.
#[inline]
pub unsafe fn span(ast: &Ast<'_>, node: NodeId) -> Span {
    unsafe { ast.span_unchecked(node) }
}

/// # Safety
///
/// `node` must be a live node in this AST.
#[inline]
pub unsafe fn set_span(ast: &mut Ast<'_>, node: NodeId, span: Span) {
    unsafe { ast.set_span_unchecked(node, span) }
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

#[inline]
pub fn push_comment(ast: &mut Ast<'_>, comment: Comment) {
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
