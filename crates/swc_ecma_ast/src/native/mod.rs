mod extra_data;
pub mod ffi;
#[cfg(feature = "internal_ffi2")]
pub mod ffi2;
mod generated {
    mod ast_builder;
    pub(super) mod ast_payload;
    mod ast_property;
}
mod string_pool;

use std::marker::PhantomData;

use swc_next_allocator::{
    Allocator, IndexSlice,
    hash_map::HashMap as ArenaHashMap,
    vec::{ArenaIndexVec, ArenaVec, multi_index_vec},
};

use self::{
    ast_payload::NodePayload,
    extra_data::{ExtraData, ExtraDataUnit},
    generated::ast_payload,
    string_pool::StringPool,
};
use crate::{
    AstNode, AstUtf8, AstWtf8, Comment, CommentPosition, Expr, ExtraDataId, Lang, NodeId, NodeKind,
    Program, SourceType, Span, Stmt, SubRange, brand, handle::SubRangeNode,
};

const _: () = {
    assert!(size_of::<NodePayload>() == 8);
    assert!(align_of::<NodePayload>() == align_of::<u32>());
};

/// Flat arena-backed AST parameterized by an invariant brand `B` (defaulting to
/// [`brand::Brand<'static>`]).
///
/// Safe scopes via [`AstCtx::with`](crate::AstCtx::with),
/// [`AstCtx::with_mut`](crate::AstCtx::with_mut), [`AstCtx::borrow`](crate::AstCtx::borrow),
/// and [`AstCtx::borrow_mut`](crate::AstCtx::borrow_mut) bind `B` to a fresh [`brand::Brand<'id>`] so
/// handles from different ASTs cannot be mixed.
///
/// # Safety
///
/// Raw handles (`B = brand::Brand<'static>`) — [`NodeId`], typed nodes,
/// [`ExtraDataId`], [`SubRange`], [`AstUtf8`], and [`AstWtf8`] — are unchecked
/// indices. Accessing the raw [`Ast<'a>`] via [`AstCtx::ast`](crate::AstCtx::ast),
/// [`AstCtx::ast_mut`](crate::AstCtx::ast_mut), [`AstCtx::into_ast`](crate::AstCtx::into_ast), or [`Ast::new`] requires
/// upholding these invariants for all subsequent uses (including later safe
/// scopes), or UB may result:
///
/// - Handles belong to this AST and point to initialized, in-bounds storage.
/// - Typed handles match the stored node kind, field/list type, and UTF-8/WTF-8
///   encoding.
/// - Mutations preserve these invariants for all retained handles and every
///   edge reachable from the root (including across unwinds).
/// - Handles invalidated by replacement or truncation are never reused, even if
///   their indices are reallocated.
pub struct Ast<'a, B = brand::Brand<'static>> {
    allocator: &'a Allocator,

    pub(crate) root: Option<NodeId>,

    pub(crate) source_type: SourceType,

    pub(crate) lang: Lang,

    attached_comments: ArenaVec<'a, Comment>,

    /// Flattening AST nodes.
    pub(crate) nodes: NodeData<'a>,

    /// Flattening AST fields.
    pub(crate) extra_data: ArenaIndexVec<'a, ExtraDataId, ExtraDataUnit>,

    /// Source-backed and decoded AST strings.
    pub(crate) strings: StringPool<'a>,

    _brand: PhantomData<fn(B) -> B>,
}

multi_index_vec! {
    /// Arena-backed structure-of-arrays storage for flattening AST nodes.
    pub(crate) struct NodeData<'a, NodeId> {
        pub(crate) span => span_mut => span_unchecked => span_mut_unchecked: Span,
        pub(crate) kind => kind_mut => kind_unchecked => kind_mut_unchecked: NodeKind,
        pub(crate) flags => flags_mut => flags_unchecked => flags_mut_unchecked: u8,
        pub(crate) data => data_mut => data_unchecked => data_mut_unchecked: NodePayload,
    }
}

impl<'a, B> Ast<'a, B> {
    #[inline]
    fn root_node_id(&self) -> NodeId<B> {
        let raw = self.root.expect("AST has no root");
        NodeId::new(raw.raw())
    }

    /// Returns the AST's root program.
    ///
    /// # Panics
    ///
    /// Panics if the AST has no root or its root is not a program.
    #[inline]
    pub fn root_program(&self) -> Program<B> {
        let root = self.root_node_id();
        assert_eq!(
            self.node_kind(root),
            NodeKind::Program,
            "AST root is not a program"
        );
        // SAFETY: The node kind was checked above.
        unsafe { Program::from_node_id_unchecked(root) }
    }

    /// Returns the AST's root expression.
    ///
    /// # Panics
    ///
    /// Panics if the AST has no root or its root is not an expression.
    #[inline]
    pub fn root_expression(&self) -> Expr<B> {
        let root = self.root_node_id();
        assert!(
            self.node_kind(root).is_expr(),
            "AST root is not an expression"
        );
        // SAFETY: The node kind was checked above.
        unsafe { Expr::from_node_id_unchecked(root) }
    }

    /// Returns the AST's root statement.
    ///
    /// # Panics
    ///
    /// Panics if the AST has no root or its root is not a statement.
    #[inline]
    pub fn root_statement(&self) -> Stmt<B> {
        let root = self.root_node_id();
        assert!(
            self.node_kind(root).is_stmt(),
            "AST root is not a statement"
        );
        // SAFETY: The node kind was checked above.
        unsafe { Stmt::from_node_id_unchecked(root) }
    }

    #[inline]
    pub(crate) fn add_node(
        &mut self,
        span: Span,
        kind: NodeKind,
        flags: u8,
        data: NodePayload,
    ) -> NodeId<B> {
        let raw = self.nodes.push(span, kind, flags, data);
        NodeId::new(raw.raw())
    }

    #[inline]
    pub fn add_sub_range<N: SubRangeNode<B>, I: IntoIterator<Item = N>>(
        &mut self,
        iter: I,
    ) -> SubRange<N> {
        let start = self.next_extra_data_id();
        for node in iter {
            let data = ExtraDataUnit::from_raw_node_id(node.into_raw_node_id());
            self.extra_data.push(data);
        }
        SubRange::new(start, self.next_extra_data_id())
    }

    #[inline]
    pub fn allocator(&self) -> &'a Allocator {
        self.allocator
    }

    /// Creates a map grouping attached comments by attachment offset.
    pub fn create_comments_map(&self) -> ArenaHashMap<'a, u32, ArenaVec<'a, Comment>> {
        let mut attached_comments =
            ArenaHashMap::with_capacity_in(self.attached_comments.len(), self.allocator);
        let allocator = self.allocator;
        for &comment in &self.attached_comments {
            let comments = attached_comments.entry(comment.attached_to);
            let comments = comments.or_insert_with(|| ArenaVec::new_in(allocator));
            comments.push(comment);
        }
        attached_comments
    }

    /// Returns attached comments in source order.
    pub fn comments(&self) -> &[Comment] {
        &self.attached_comments
    }

    /// Retains only attached comments matching `predicate`, preserving source order.
    pub fn retain_comments(&mut self, predicate: impl FnMut(&Comment) -> bool) {
        self.attached_comments.retain(predicate);
    }

    /// Retargets comment attachment offsets while preserving source order.
    ///
    /// The callback receives each comment's position and current attachment
    /// offset. Returning `Some` replaces the offset, while `None` leaves it
    /// unchanged.
    pub fn retarget_comments(
        &mut self,
        mut retarget: impl FnMut(CommentPosition, u32) -> Option<u32>,
    ) {
        for comment in &mut self.attached_comments {
            if let Some(attached_to) = retarget(comment.position, comment.attached_to) {
                comment.attached_to = attached_to;
            }
        }
    }

    #[inline]
    pub fn source_type(&self) -> SourceType {
        self.source_type
    }

    #[inline]
    pub fn lang(&self) -> Lang {
        self.lang
    }

    #[inline]
    pub fn is_ts(&self) -> bool {
        self.lang.is_typescript()
    }

    #[inline]
    pub fn is_jsx(&self) -> bool {
        self.lang.is_jsx()
    }

    #[inline]
    pub fn is_module(&self) -> bool {
        self.source_type == SourceType::Module
    }

    #[inline]
    pub fn source(&self) -> &'a str {
        self.strings.source
    }

    #[inline]
    pub fn add_utf8(&mut self, value: &str) -> AstUtf8<B> {
        self.strings.add_utf8(value)
    }

    #[inline]
    pub fn add_wtf8(&mut self, value: &swc_next_allocator::wtf8::Wtf8) -> AstWtf8<B> {
        self.strings.add_wtf8(value)
    }

    /// Borrows immutable string bytes for the source/allocator lifetime.
    /// The reference remains valid when strings are added or the AST is dropped.
    #[inline]
    pub fn get_utf8(&self, id: AstUtf8<B>) -> &'a str {
        self.strings.get_utf8(id)
    }

    /// Borrows immutable string bytes for the source/allocator lifetime.
    /// The reference remains valid when strings are added or the AST is dropped.
    #[inline]
    pub fn get_wtf8(&self, id: AstWtf8<B>) -> &'a swc_next_allocator::wtf8::Wtf8 {
        self.strings.get_wtf8(id)
    }

    #[inline]
    pub fn empty_utf8(&self) -> AstUtf8<B> {
        AstUtf8::EMPTY
    }

    #[inline]
    pub fn empty_wtf8(&self) -> AstWtf8<B> {
        AstWtf8::EMPTY
    }

    #[inline]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Returns the number of four-byte units in the out-of-line field table.
    #[inline]
    pub fn extra_data_count(&self) -> usize {
        self.extra_data.len()
    }

    /// Returns the concrete type stored at `node_id`.
    #[inline]
    pub fn node_kind(&self, node_id: NodeId<B>) -> NodeKind {
        *self.nodes.kind(node_id.into_raw())
    }

    /// Returns the kind column of the node table, indexed by raw [`NodeId`].
    #[inline]
    pub fn node_kinds(&self) -> &IndexSlice<NodeId, [NodeKind]> {
        // SAFETY: The kind column stores one initialized `NodeKind` per stored node.
        let slice =
            unsafe { std::slice::from_raw_parts(self.nodes.kind.as_ptr(), self.nodes.len()) };
        IndexSlice::new(slice)
    }

    /// Returns the source span stored for `node_id`.
    #[inline]
    pub fn span(&self, node_id: NodeId<B>) -> Span {
        *self.nodes.span(node_id.into_raw())
    }

    #[inline(always)]
    pub(crate) unsafe fn node_kind_unchecked(&self, node: NodeId<B>) -> NodeKind {
        unsafe { *self.nodes.kind_unchecked(node.into_raw()) }
    }

    #[inline(always)]
    pub(crate) unsafe fn span_unchecked(&self, node: NodeId<B>) -> Span {
        unsafe { *self.nodes.span_unchecked(node.into_raw()) }
    }

    #[inline(always)]
    pub(crate) unsafe fn set_span_unchecked(&mut self, node: NodeId<B>, span: Span) {
        unsafe { *self.nodes.span_mut_unchecked(node.into_raw()) = span }
    }

    /// # Safety
    ///
    /// The live node must have a partial payload.
    #[inline(always)]
    pub(crate) unsafe fn extra_data_start(&self, node: NodeId<B>) -> ExtraDataId {
        // Every generated partial payload stores its extra-data start at byte 4.
        const EXTRA_START_OFFSET: usize = 4;
        unsafe {
            let payload = &self.nodes.data_unchecked(node.into_raw()).raw;
            ExtraDataId::from_raw(
                payload
                    .as_ptr()
                    .add(EXTRA_START_OFFSET)
                    .cast::<u32>()
                    .read(),
            )
        }
    }

    #[inline(always)]
    pub(crate) unsafe fn read_list_slot(&self, slot: ExtraDataId) -> u32 {
        unsafe { self.extra_data.get_unchecked(slot).optional_node_id }
    }

    #[inline(always)]
    pub(crate) unsafe fn read_extra_pair(&self, offset: ExtraDataId) -> (u32, u32) {
        let range = unsafe { self.read_extra_data(offset).sub_range };
        (range.start.raw(), range.end.raw())
    }

    #[inline]
    pub(crate) unsafe fn write_list_slot(&mut self, slot: ExtraDataId, node: u32) {
        unsafe { *self.extra_data.get_unchecked_mut(slot) = ExtraDataUnit::from_raw_node_id(node) }
    }
}

impl<'a> Ast<'a, brand::Brand<'static>> {
    /// Replace `old`'s node data with `new`'s while preserving `old`'s node ID.
    ///
    /// # Safety
    ///
    /// Replacing the data may change the concrete node kind stored at `old`,
    /// invalidating typed handles and AST edges that refer to it.
    /// The caller must ensure that every typed handle and every AST edge used
    /// after this call accepts the replacement kind.
    /// In particular, a handle for `old`'s previous concrete kind must never be
    /// used to access node-specific data after the replacement.
    #[inline]
    pub unsafe fn set_data(&mut self, old: NodeId, new: NodeId) {
        let span = *self.nodes.span(new);
        let kind = *self.nodes.kind(new);
        let flags = *self.nodes.flags(new);
        let data = *self.nodes.data(new);
        *self.nodes.span_mut(old) = span;
        *self.nodes.kind_mut(old) = kind;
        *self.nodes.flags_mut(old) = flags;
        *self.nodes.data_mut(old) = data;
    }

    /// Replace `old` with a newly built `new` node, discard the temporary node,
    /// and return a typed handle that preserves `old`'s node ID.
    ///
    /// # Safety
    ///
    /// Replacing the data may change the concrete node kind stored at `old`,
    /// invalidating typed handles and AST edges that refer to it. The caller
    /// must ensure that every typed handle and every AST edge used after this
    /// call accepts `New`'s concrete kind. In particular, a handle for `old`'s
    /// previous concrete kind must never be used to access node-specific data
    /// after the replacement.
    ///
    /// `new` must be an unattached temporary node at the end of the node table.
    /// No handle or AST edge may refer to `new` after this call, and the moved
    /// payload must not contain a reference to `new`, because its slot is
    /// removed before this function returns.
    #[inline]
    pub unsafe fn replace_data<Old: AstNode, New: AstNode>(&mut self, old: Old, new: New) -> New {
        let old = old.node_id();
        unsafe {
            self.replace_node_data(old, new.node_id());
            New::from_node_id_unchecked(old)
        }
    }

    #[inline]
    unsafe fn replace_node_data(&mut self, old: NodeId, new: NodeId) {
        assert_ne!(old, new);
        assert_eq!(new.index() + 1, self.nodes.len());
        unsafe { self.set_data(old, new) };
        self.nodes.truncate(new.index());
    }
}

#[doc(hidden)]
impl<'a> Ast<'a, brand::Brand<'static>> {
    /// Create a flattening AST backed by `source` and `allocator`.
    ///
    /// # Safety
    ///
    /// The caller must uphold the handle invariants documented on [`Ast`]
    /// throughout all subsequent uses of the returned AST and its handles.
    pub unsafe fn new(source: &'a str, allocator: &'a Allocator) -> Self {
        Self {
            allocator,
            root: None,
            source_type: SourceType::Module,
            lang: Lang::Js,
            attached_comments: ArenaVec::new_in(allocator),
            nodes: NodeData::new_in(allocator),
            extra_data: ArenaIndexVec::with_capacity_in(0, allocator),
            strings: StringPool::new_in(allocator, source),
            _brand: PhantomData,
        }
    }

    /// Rewinds node and out-of-line field storage to an earlier checkpoint.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the root, retained nodes, and retained
    /// out-of-line fields do not refer to removed nodes or fields. Every
    /// out-of-line field range used after this call must remain fully within
    /// the retained storage.
    ///
    /// Handles, indices, and ranges that refer to removed storage must never be
    /// used to access the AST again, even if subsequent allocations reuse their
    /// indices.
    #[inline]
    pub unsafe fn truncate(&mut self, nodes_len: usize, extra_data_len: usize) {
        assert!(nodes_len <= self.nodes.len());
        assert!(extra_data_len <= self.extra_data.len());
        self.nodes.truncate(nodes_len);
        self.extra_data.truncate(extra_data_len);
    }

    /// Replaces attached comments while preserving source order.
    ///
    /// Restricted to raw [`Ast<'a>`] because downstream consumers rely on
    /// attached comment spans pointing to valid UTF-8 comment ranges in `self.source()`.
    pub fn set_attached_comments(&mut self, comments: ArenaVec<'a, Comment>) {
        self.attached_comments = comments;
    }

    /// Appends raw node IDs (or `u32::MAX` sentinels when `N` is `Option<T>`)
    /// into `extra_data` and returns the typed [`SubRange`].
    ///
    /// # Safety
    ///
    /// Every element in `ids` must be a valid node ID for `N` in this AST
    /// (or `NodeId::from_raw_unchecked(u32::MAX)` when `N` is `Option<T>`).
    #[doc(hidden)]
    #[inline]
    pub unsafe fn add_sub_range_from_raw_ids<N: SubRangeNode>(
        &mut self,
        ids: &[NodeId],
    ) -> SubRange<N> {
        const {
            assert!(std::mem::size_of::<NodeId>() == std::mem::size_of::<ExtraDataUnit>());
            assert!(std::mem::align_of::<NodeId>() == std::mem::align_of::<ExtraDataUnit>());
        }

        let len = ids.len();
        if len == 0 {
            return SubRange::empty();
        }

        #[cfg(debug_assertions)]
        for &id in ids {
            if id.raw() == u32::MAX {
                assert!(
                    N::ALLOWS_NONE,
                    "sentinel NodeId(u32::MAX) is only valid for Option<T> sub-ranges"
                );
            } else {
                assert!(
                    id.index() < self.nodes.len(),
                    "raw NodeId {} out of bounds for AST with {} nodes",
                    id.raw(),
                    self.nodes.len()
                );
            }
        }

        let old_len = self.extra_data.len();
        let new_len = if len > self.extra_data.capacity() - old_len {
            self.reserve_extra_data_cold(len)
        } else {
            (old_len + len) as u32
        };

        let src = ids.as_ptr().cast::<ExtraDataUnit>();
        // SAFETY: Capacity for `old_len + len` elements was ensured above, `ids` cannot
        // overlap the mutably borrowed `extra_data` buffer, and `NodeId` and
        // `ExtraDataUnit` share identical 4-byte layout.
        unsafe {
            let dst = self.extra_data.as_mut_ptr().add(old_len);
            if len == 1 {
                dst.write(src.read());
            } else if len <= 4 {
                // Overlapping two-element head and tail copies cover lengths 2, 3, and 4
                // inline without invoking `libc::memcpy`.
                let tail = len - 2;
                std::ptr::copy_nonoverlapping(src, dst, 2);
                std::ptr::copy_nonoverlapping(src.add(tail), dst.add(tail), 2);
            } else {
                std::ptr::copy_nonoverlapping(src, dst, len);
            }
            self.extra_data.set_len(new_len as usize);
        }

        SubRange::new(
            ExtraDataId::from_usize_unchecked(old_len),
            ExtraDataId::from_raw(new_len),
        )
    }

    #[cold]
    #[inline(never)]
    fn reserve_extra_data_cold(&mut self, additional: usize) -> u32 {
        self.extra_data.reserve(additional);
        debug_assert!(self.extra_data.len() + additional <= u32::MAX as usize);
        (self.extra_data.len() + additional) as u32
    }
}

#[doc(hidden)]
impl<'a, B> Ast<'a, B> {
    #[inline]
    pub fn set_source_metadata(&mut self, source_type: SourceType, lang: Lang) {
        self.source_type = source_type;
        self.lang = lang;
    }

    /// Removes all attached comments.
    pub fn clear_attached_comments(&mut self) {
        self.attached_comments.clear();
    }

    /// Sets a program as the AST root.
    #[inline]
    pub fn set_root_program(&mut self, root: Program<B>) {
        self.root = Some(root.node_id().into_raw());
    }

    /// Sets an expression as the AST root.
    #[inline]
    pub fn set_root_expression(&mut self, root: Expr<B>) {
        self.root = Some(root.node_id().into_raw());
    }

    /// Sets a statement as the AST root.
    #[inline]
    pub fn set_root_statement(&mut self, root: Stmt<B>) {
        self.root = Some(root.node_id().into_raw());
    }

    /// Reserves storage for parser output without changing logical lengths.
    #[inline]
    pub fn reserve(&mut self, additional_nodes: usize, additional_extra_data: usize) {
        self.nodes.reserve(additional_nodes);
        self.extra_data.reserve(additional_extra_data);
    }
}

#[doc(hidden)]
impl<B> Ast<'_, B> {
    /// Reads a two-unit value whose schema determines its active union field.
    ///
    /// # Safety
    /// `offset` must identify two initialized units with the expected field representation.
    #[inline]
    pub(crate) unsafe fn read_extra_data(&self, offset: ExtraDataId) -> ExtraData {
        debug_assert!(offset.index() + 2 <= self.extra_data.len());
        // SAFETY: Both types have four-byte alignment; the caller guarantees two units.
        unsafe {
            self.extra_data
                .as_raw_slice()
                .as_ptr()
                .add(offset.index())
                .cast::<ExtraData>()
                .read()
        }
    }

    /// Writes a two-unit value into an existing schema field.
    ///
    /// # Safety
    /// `offset` must identify two initialized units assigned to this field.
    #[inline]
    pub(crate) unsafe fn write_extra_data(&mut self, offset: ExtraDataId, value: ExtraData) {
        debug_assert!(offset.index() + 2 <= self.extra_data.len());
        // SAFETY: Both types have four-byte alignment; the caller guarantees two units.
        unsafe {
            self.extra_data
                .as_mut_ptr()
                .add(offset.index())
                .cast::<ExtraData>()
                .write(value)
        }
    }

    /// Append pre-encoded extra data and return its starting index.
    #[inline]
    pub(crate) fn add_extra_data_slice(&mut self, data: &[ExtraDataUnit]) -> ExtraDataId {
        let start = self.next_extra_data_id();
        self.extra_data.extend_from_slice_copy(data);
        start
    }

    #[cold]
    #[inline(never)]
    pub(crate) unsafe fn write_extra_unit_cold(
        &mut self,
        start: usize,
        field_offset: usize,
        value: u32,
    ) {
        let offset = unsafe { start.unchecked_add(field_offset) };
        debug_assert!(offset < self.extra_data.len());
        unsafe {
            *self
                .extra_data
                .get_unchecked_mut(ExtraDataId::from_usize_unchecked(offset)) =
                ExtraDataUnit { word: value };
        }
    }

    #[cold]
    #[inline(never)]
    pub(crate) unsafe fn write_extra_pair_cold(
        &mut self,
        start: usize,
        field_offset: usize,
        low: u32,
        high: u32,
    ) {
        let offset = unsafe { start.unchecked_add(field_offset) };
        debug_assert!(offset + 2 <= self.extra_data.len());
        unsafe {
            self.write_extra_data(
                ExtraDataId::from_usize_unchecked(offset),
                ExtraData {
                    units: [ExtraDataUnit { word: low }, ExtraDataUnit { word: high }],
                },
            );
        }
    }

    #[inline]
    fn next_extra_data_id(&self) -> ExtraDataId {
        self.extra_data.next_idx()
    }
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;

    use crate::{AstCtx, AstNode, Span};

    #[test]
    fn raw_node_lists() {
        let allocator = Allocator::new();
        let mut context = AstCtx::new("", &allocator);
        // SAFETY: Every handle below is created and used within this AST.
        let ast = unsafe { context.ast_mut() };
        let first = ast.stmt_empty_statement(Span::new(0, 0));
        let second = ast.stmt_empty_statement(Span::new(0, 0));
        let third = ast.stmt_empty_statement(Span::new(1, 1));
        let fourth = ast.stmt_empty_statement(Span::new(2, 2));
        let fifth = ast.stmt_empty_statement(Span::new(3, 3));

        let empty = unsafe { ast.add_sub_range_from_raw_ids::<crate::Stmt>(&[]) };
        assert!(empty.is_empty());

        let small_ids = [first.node_id(), second.node_id(), third.node_id()];
        let small = unsafe { ast.add_sub_range_from_raw_ids::<crate::Stmt>(&small_ids) };
        assert_eq!(small.len(), 3);
        assert_eq!(small.get_node(ast, 0).unwrap().node_id(), first.node_id());
        assert_eq!(small.get_node(ast, 1).unwrap().node_id(), second.node_id());
        assert_eq!(small.get_node(ast, 2).unwrap().node_id(), third.node_id());

        let large_ids = [
            first.node_id(),
            second.node_id(),
            third.node_id(),
            fourth.node_id(),
            fifth.node_id(),
        ];
        let large = unsafe { ast.add_sub_range_from_raw_ids::<crate::Stmt>(&large_ids) };
        assert_eq!(large.len(), 5);
        for (i, expected) in large_ids.iter().enumerate() {
            assert_eq!(large.get_node(ast, i).unwrap().node_id(), *expected);
        }

        let none = crate::NodeId::from_raw_unchecked(u32::MAX);
        let opt_small_ids = [first.node_id(), none, second.node_id()];
        let opt_small =
            unsafe { ast.add_sub_range_from_raw_ids::<Option<crate::Stmt>>(&opt_small_ids) };
        assert_eq!(
            opt_small.get_node(ast, 0).unwrap().map(AstNode::node_id),
            Some(first.node_id())
        );
        assert!(opt_small.get_node(ast, 1).unwrap().is_none());
        assert_eq!(
            opt_small.get_node(ast, 2).unwrap().map(AstNode::node_id),
            Some(second.node_id())
        );

        let opt_large_ids = [
            none,
            first.node_id(),
            none,
            second.node_id(),
            third.node_id(),
        ];
        let opt_large =
            unsafe { ast.add_sub_range_from_raw_ids::<Option<crate::Stmt>>(&opt_large_ids) };
        assert!(opt_large.get_node(ast, 0).unwrap().is_none());
        assert_eq!(
            opt_large.get_node(ast, 1).unwrap().map(AstNode::node_id),
            Some(first.node_id())
        );
        assert!(opt_large.get_node(ast, 2).unwrap().is_none());
        assert_eq!(
            opt_large.get_node(ast, 3).unwrap().map(AstNode::node_id),
            Some(second.node_id())
        );
        assert_eq!(
            opt_large.get_node(ast, 4).unwrap().map(AstNode::node_id),
            Some(third.node_id())
        );
    }
}
