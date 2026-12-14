//! Rust wrappers for the SWC AST provider's Wasm exports.

use std::{
    cell::OnceCell,
    marker::PhantomData,
    ptr::{NonNull, with_exposed_provenance},
    slice,
};

use swc_next_allocator::{Allocator, hash_map::HashMap as ArenaHashMap, vec::ArenaVec, wtf8::Wtf8};

use crate::{__private::node_id_from_raw, brand::Brand, node_id::SubRangeNode, *};

use super::wire::{OptionalWire, Wire, unpack, wasm_enum};

// The provider receives AST addresses as Rust references, which lower to the
// same Wasm i32 type as the handle used by these imports.
macro_rules! wasm_node {
    ($brand:ident, $node:ident, $builder:ident => $build:ident;
     $($arg:ident: $ty:ty, $raw_ty:ty, $getter:ident => $get:ident, $setter:ident => $set:ident;)*) => {
        #[link(wasm_import_module = "swc_ast_v1")]
        unsafe extern "C" {
            fn $build(ctx: u32, span: u64, $($arg: <$raw_ty as Wire>::Raw),*) -> u32;
            $(
                fn $get(ctx: u32, node: u32) -> <$raw_ty as Wire>::Raw;
                fn $set(ctx: u32, node: u32, value: <$raw_ty as Wire>::Raw);
            )*
        }

        impl<$brand> Ast<'_, $brand> {
            #[inline]
            #[allow(clippy::too_many_arguments)]
            pub fn $builder(&mut self, span: Span, $($arg: $ty),*) -> $node<$brand> {
                let node = unsafe { $build(self.handle, span.encode(), $($arg.encode()),*) };
                $node::decode(node)
            }
        }

        impl<$brand> $node<$brand> {
            $(
                #[inline]
                pub fn $getter(self, ast: &Ast<'_, $brand>) -> $ty {
                    <$ty>::decode(unsafe { $get(ast.handle, self.encode()) })
                }

                #[inline]
                pub fn $setter(self, ast: &mut Ast<'_, $brand>, $arg: $ty) {
                    unsafe { $set(ast.handle, self.encode(), $arg.encode()) }
                }
            )*
        }
    };
}

#[path = "../generated/wasm_accessors.rs"]
mod ast_accessors;

#[link(wasm_import_module = "swc_ast_v1")]
unsafe extern "C" {
    fn ast_walk_nodes(ctx: u32, kinds: *const NodeKind, len: usize) -> u64;
    fn ast_root(ctx: u32) -> u32;
    fn ast_set_root(ctx: u32, node: u32);
    fn ast_kind_slots(ctx: u32) -> u64;
    fn ast_span(ctx: u32, node: u32) -> u64;
    fn ast_set_span(ctx: u32, node: u32, span: u64);
    fn ast_extra_count(ctx: u32) -> u32;
    fn ast_read_list_slot(ctx: u32, slot: u32) -> u32;
    fn ast_extra_data_start(ctx: u32, node: u32) -> u32;
    fn ast_write_list_slot(ctx: u32, slot: u32, node: u32);
    fn ast_push_list_slot(ctx: u32, node: u32);
    fn ast_source_type(ctx: u32) -> SourceType;
    fn ast_lang(ctx: u32) -> Lang;
    fn ast_set_metadata(ctx: u32, source_type: SourceType, lang: Lang);
    fn ast_reserve(ctx: u32, nodes: u32, extra: u32);
    fn ast_truncate(ctx: u32, nodes: u32, extra: u32);
    fn ast_set_data(ctx: u32, old: u32, new: u32);
    fn ast_replace_data(ctx: u32, old: u32, new: u32);
    fn ast_new(ptr: *const u8, len: usize) -> u32;
    fn ast_drop(ctx: u32);
    fn ast_source(ctx: u32) -> u64;
    fn ast_get_string(ctx: u32, id: u64) -> u64;
    fn ast_add_utf8(ctx: u32, ptr: *const u8, len: usize) -> u64;
    fn ast_add_wtf8(ctx: u32, ptr: *const u8, len: usize) -> u64;
    fn ast_comments(ctx: u32) -> u64;
    fn ast_comment_count(ctx: u32) -> u32;
    fn ast_comment(ctx: u32, index: u32) -> Comment;
    fn ast_push_comment(ctx: u32, comment: &Comment);
    fn ast_clear_comments(ctx: u32);
    fn ast_set_comment_attachment(ctx: u32, index: u32, offset: u32);
}

/// A handle to an AST stored in the linked SWC AST module.
///
/// Node, list and string handles must come from this AST and remain valid
/// for every use. String ranges must have the UTF-8 or WTF-8 encoding
/// corresponding to their handle type. [`AstCtx::with_mut`] gives each AST
/// scope a fresh brand. Raw access via [`AstCtx::ast_mut`] requires keeping
/// handles from different ASTs separate, including root handles.
pub struct Ast<'a, B = Brand<'static>> {
    handle: u32,
    kinds: KindSlots,
    owned: bool,
    allocator: &'a Allocator,
    source: OnceCell<&'a str>,
    comments: OnceCell<&'a [Comment]>,
    _brand: PhantomData<fn(B) -> B>,
}

struct KindSlots {
    table: *const NonNull<NodeKind>,
    len: *const u32,
}

impl KindSlots {
    // The handle must refer to a live provider-owned AST for all slot reads.
    unsafe fn for_handle(handle: u32) -> Self {
        let (table, len) = unpack(unsafe { ast_kind_slots(handle) });
        Self {
            table: with_exposed_provenance(table as usize),
            len: with_exposed_provenance(len as usize),
        }
    }
}

impl<B> Drop for Ast<'_, B> {
    fn drop(&mut self) {
        if self.owned {
            unsafe { ast_drop(self.handle) };
        }
    }
}

impl<'a, B> Ast<'a, B> {
    /// Collects matching nodes reachable from the AST root in preorder.
    ///
    /// The iterator owns a snapshot of the handles, so later edits can change
    /// reachability. Node IDs remain subject to the AST's handle invariants.
    pub fn walk_nodes<const N: usize>(
        &self,
        kinds: [NodeKind; N],
    ) -> impl Iterator<Item = (NodeKind, NodeId<B>)> + use<'a, B, N> {
        // SAFETY: The provider reads the filter during the call and returns an
        // owned boxed slice allocated by the guest's allocator.
        let (ptr, len) = unpack(unsafe { ast_walk_nodes(self.handle, kinds.as_ptr(), N) });
        let nodes = unsafe {
            Box::from_raw(std::ptr::slice_from_raw_parts_mut(
                ptr as *mut u64,
                len as usize,
            ))
        };
        nodes.into_iter().map(move |node| {
            let (id, slot) = unpack(node);
            (kinds[slot as usize], unsafe { node_id_from_raw(id) })
        })
    }

    fn root_node_id(&self) -> NodeId<B> {
        unsafe { node_id_from_raw(ast_root(self.handle)) }
    }

    pub fn root_program(&self) -> Program<B> {
        let root = self.root_node_id();
        assert_eq!(
            self.node_kind(root),
            NodeKind::Program,
            "AST root is not a program"
        );
        Program::decode(root.index() as u32)
    }

    pub fn root_expression(&self) -> Expr<B> {
        let root = self.root_node_id();
        assert!(
            self.node_kind(root).is_expr(),
            "AST root is not an expression"
        );
        Expr::decode(root.index() as u32)
    }

    pub fn root_statement(&self) -> Stmt<B> {
        let root = self.root_node_id();
        assert!(
            self.node_kind(root).is_stmt(),
            "AST root is not a statement"
        );
        Stmt::decode(root.index() as u32)
    }

    pub fn add_sub_range<N: SubRangeNode<B>, I: IntoIterator<Item = N>>(
        &mut self,
        iter: I,
    ) -> SubRange<N> {
        let start = self.extra_data_count();
        for node in iter {
            unsafe { ast_push_list_slot(self.handle, node.into_raw_node_id()) };
        }
        SubRange::new(
            ExtraDataId::from_usize(start),
            ExtraDataId::from_usize(self.extra_data_count()),
        )
    }

    pub fn set_source_metadata(&mut self, source_type: SourceType, lang: Lang) {
        unsafe { ast_set_metadata(self.handle, source_type, lang) };
    }

    pub fn clear_attached_comments(&mut self) {
        self.comments.take();
        unsafe { ast_clear_comments(self.handle) };
    }

    pub fn set_root_program(&mut self, root: Program<B>) {
        unsafe { ast_set_root(self.handle, root.encode()) };
    }

    pub fn set_root_expression(&mut self, root: Expr<B>) {
        unsafe { ast_set_root(self.handle, root.encode()) };
    }

    pub fn set_root_statement(&mut self, root: Stmt<B>) {
        unsafe { ast_set_root(self.handle, root.encode()) };
    }

    pub fn reserve(&mut self, additional_nodes: usize, additional_extra_data: usize) {
        unsafe {
            ast_reserve(
                self.handle,
                additional_nodes as u32,
                additional_extra_data as u32,
            )
        };
    }

    pub fn allocator(&self) -> &'a Allocator {
        self.allocator
    }

    pub fn create_comments_map(&self) -> ArenaHashMap<'a, u32, ArenaVec<'a, Comment>> {
        let comments = self.comments();
        let mut map = ArenaHashMap::with_capacity_in(comments.len(), self.allocator);
        for &comment in comments {
            map.entry(comment.attached_to)
                .or_insert_with(|| ArenaVec::new_in(self.allocator))
                .push(comment);
        }
        map
    }

    pub fn comments(&self) -> &[Comment] {
        self.comments.get_or_init(|| {
            let (ptr, len) = unpack(unsafe { ast_comments(self.handle) });
            if len == 0 {
                return &[];
            }
            // SAFETY: The provider returns its live comment table, which stays
            // in place until a guest comment mutation invalidates this cache.
            let comments = unsafe { slice::from_raw_parts(ptr as *const Comment, len as usize) };
            if self.owned {
                // A guest-owned AST can be dropped before its allocator.
                let mut copy = ArenaVec::with_capacity_in(comments.len(), self.allocator);
                copy.extend_from_slice_copy(comments);
                copy.into_bump_slice()
            } else {
                comments
            }
        })
    }

    fn comment_at(&self, index: u32) -> Comment {
        unsafe { ast_comment(self.handle, index) }
    }

    pub fn retarget_comments(
        &mut self,
        mut retarget: impl FnMut(CommentPosition, u32) -> Option<u32>,
    ) {
        self.comments.take();
        let len = unsafe { ast_comment_count(self.handle) };
        for index in 0..len {
            let comment = self.comment_at(index);
            if let Some(offset) = retarget(comment.position, comment.attached_to) {
                unsafe { ast_set_comment_attachment(self.handle, index, offset) };
            }
        }
    }

    pub fn source_type(&self) -> SourceType {
        unsafe { ast_source_type(self.handle) }
    }

    pub fn lang(&self) -> Lang {
        unsafe { ast_lang(self.handle) }
    }

    pub fn is_ts(&self) -> bool {
        self.lang().is_typescript()
    }

    pub fn is_jsx(&self) -> bool {
        self.lang().is_jsx()
    }

    pub fn is_module(&self) -> bool {
        self.source_type() == SourceType::Module
    }

    pub fn source(&self) -> &'a str {
        self.source.get_or_init(|| {
            let bytes = self.read_bytes(unsafe { ast_source(self.handle) });
            // SAFETY: The provider returns the AST source as UTF-8 bytes.
            unsafe { std::str::from_utf8_unchecked(bytes) }
        })
    }

    fn read_bytes(&self, region: u64) -> &'a [u8] {
        let (ptr, len) = unpack(region);
        if len == 0 {
            return &[];
        }
        // SAFETY: The range was returned by the AST provider and contains
        // initialized immutable bytes in shared memory.
        let bytes = unsafe { slice::from_raw_parts(ptr as *const u8, len as usize) };
        if self.owned {
            // An AST created by the guest can be dropped before its allocator.
            return swc_next_allocator::CloneIn::clone_in(&bytes, self.allocator);
        }
        // The primary AST lives throughout the guest call, and its arena keeps
        // previously returned strings alive when new strings are added.
        bytes
    }

    pub fn add_utf8(&mut self, value: &str) -> AstUtf8<B> {
        AstUtf8::decode(unsafe { ast_add_utf8(self.handle, value.as_ptr(), value.len()) })
    }

    pub fn add_wtf8(&mut self, value: &Wtf8) -> AstWtf8<B> {
        let bytes = value.as_bytes();
        AstWtf8::decode(unsafe { ast_add_wtf8(self.handle, bytes.as_ptr(), bytes.len()) })
    }

    pub fn get_utf8(&self, id: AstUtf8<B>) -> &'a str {
        // SAFETY: A valid AstUtf8 handle refers to UTF-8 bytes in this AST.
        unsafe { std::str::from_utf8_unchecked(self.string_bytes(id.into())) }
    }

    pub fn get_wtf8(&self, id: AstWtf8<B>) -> &'a Wtf8 {
        // SAFETY: A valid AstWtf8 handle refers to WTF-8 bytes in this AST.
        unsafe { Wtf8::from_bytes_unchecked(self.string_bytes(id)) }
    }

    fn string_bytes(&self, id: AstWtf8<B>) -> &'a [u8] {
        let (start, end) = unpack(id.raw());
        if let Some(source) = self.source.get()
            && let Some(bytes) = source.as_bytes().get(start as usize..end as usize)
        {
            return bytes;
        }
        self.read_bytes(unsafe { ast_get_string(self.handle, id.encode()) })
    }

    pub fn empty_utf8(&self) -> AstUtf8<B> {
        AstUtf8::EMPTY
    }

    pub fn empty_wtf8(&self) -> AstWtf8<B> {
        AstWtf8::EMPTY
    }

    #[inline]
    pub fn node_count(&self) -> usize {
        // The provider owns the live length field for this handle.
        unsafe { self.kinds.len.read() as usize }
    }

    pub fn extra_data_count(&self) -> usize {
        unsafe { ast_extra_count(self.handle) as usize }
    }

    #[inline]
    pub fn node_kind(&self, node: NodeId<B>) -> NodeKind {
        assert!(node.index() < self.node_count(), "node index out of bounds");
        unsafe { self.node_kind_unchecked(node) }
    }

    pub fn span(&self, node: NodeId<B>) -> Span {
        Span::decode(unsafe { ast_span(self.handle, node.index() as u32) })
    }

    #[inline(always)]
    pub(crate) unsafe fn node_kind_unchecked(&self, node: NodeId<B>) -> NodeKind {
        // Reload the pointer slot: a provider mutation can grow or replace the
        // table. The matching provider stores initialized NodeKind values.
        unsafe { self.kinds.table.read().as_ptr().add(node.index()).read() }
    }

    pub(crate) unsafe fn span_unchecked(&self, node: NodeId<B>) -> Span {
        self.span(node)
    }

    pub(crate) unsafe fn set_span_unchecked(&mut self, node: NodeId<B>, span: Span) {
        unsafe { ast_set_span(self.handle, node.index() as u32, span.encode()) };
    }

    pub(crate) unsafe fn read_list_slot(&self, slot: ExtraDataId) -> u32 {
        unsafe { ast_read_list_slot(self.handle, slot.index() as u32) }
    }

    pub(crate) unsafe fn write_list_slot(&mut self, slot: ExtraDataId, node: u32) {
        unsafe { ast_write_list_slot(self.handle, slot.index() as u32, node) };
    }

    pub(crate) unsafe fn extra_data_start(&self, node: NodeId<B>) -> ExtraDataId {
        ExtraDataId::from_raw(unsafe { ast_extra_data_start(self.handle, node.index() as u32) })
    }

    pub(crate) unsafe fn read_extra_unit(&self, offset: ExtraDataId) -> ExtraDataUnit {
        ExtraDataUnit::from_raw_node_id(unsafe { self.read_list_slot(offset) })
    }

    pub(crate) unsafe fn read_extra_data(&self, offset: ExtraDataId) -> ExtraData {
        let start = offset.index() as u32;
        ExtraData {
            units: [
                ExtraDataUnit {
                    word: unsafe { ast_read_list_slot(self.handle, start) },
                },
                ExtraDataUnit {
                    word: unsafe { ast_read_list_slot(self.handle, start + 1) },
                },
            ],
        }
    }

    pub(crate) unsafe fn write_extra_unit_cold(
        &mut self,
        start: usize,
        field_offset: usize,
        value: ExtraDataUnit,
    ) {
        unsafe {
            ast_write_list_slot(self.handle, (start + field_offset) as u32, value.raw());
        }
    }

    pub(crate) unsafe fn write_extra_data_cold(
        &mut self,
        start: usize,
        field_offset: usize,
        value: ExtraData,
    ) {
        let offset = start + field_offset;
        let units = unsafe { value.units };
        unsafe {
            ast_write_list_slot(self.handle, offset as u32, units[0].raw());
            ast_write_list_slot(self.handle, (offset + 1) as u32, units[1].raw());
        }
    }
}

#[doc(hidden)]
impl<'a> Ast<'a> {
    /// Creates an empty AST with the given source.
    ///
    /// # Safety
    ///
    /// The caller must uphold the handle invariants of [`Ast`].
    pub unsafe fn new(source: &'a str, allocator: &'a Allocator) -> Self {
        let handle = unsafe { ast_new(source.as_ptr(), source.len()) };
        Self {
            handle,
            kinds: unsafe { KindSlots::for_handle(handle) },
            owned: true,
            allocator,
            source: OnceCell::from(source),
            comments: OnceCell::new(),
            _brand: PhantomData,
        }
    }

    /// # Safety
    ///
    /// The replacement must preserve all live handles and AST edges.
    pub unsafe fn set_data(&mut self, old: NodeId, new: NodeId) {
        unsafe { ast_set_data(self.handle, old.index() as u32, new.index() as u32) };
    }

    /// # Safety
    ///
    /// The replacement must preserve all live handles and AST edges.
    /// The temporary `new` node must be unattached and last in the node table.
    pub unsafe fn replace_data<Old: AstNode, New: AstNode>(&mut self, old: Old, new: New) -> New {
        let old = old.node_id();
        unsafe {
            ast_replace_data(
                self.handle,
                old.index() as u32,
                new.node_id().index() as u32,
            );
            New::from_node_id_unchecked(old)
        }
    }

    pub fn set_attached_comments(&mut self, comments: ArenaVec<'a, Comment>) {
        self.clear_attached_comments();
        for comment in comments {
            unsafe { ast_push_comment(self.handle, &comment) };
        }
    }

    /// # Safety
    ///
    /// The caller must ensure no live handle or AST edge refers to removed storage.
    pub unsafe fn truncate(&mut self, nodes_len: usize, extra_data_len: usize) {
        unsafe { ast_truncate(self.handle, nodes_len as u32, extra_data_len as u32) };
    }
}

/// Consumes `handle` and returns ownership of the transformed AST to the host.
///
/// # Safety
///
/// `handle` must be an owned provider AST with no other live users.
#[doc(hidden)]
pub unsafe fn run(handle: u32, transform: fn(&mut AstCtx<'_>)) -> u32 {
    let allocator = Allocator::new();
    let mut ctx = AstCtx::from(Ast {
        handle,
        kinds: unsafe { KindSlots::for_handle(handle) },
        owned: false,
        allocator: &allocator,
        source: OnceCell::new(),
        comments: OnceCell::new(),
        _brand: PhantomData,
    });
    transform(&mut ctx);

    // SAFETY: The transform preserves the AST's handle invariants.
    let mut result = unsafe { ctx.into_ast() };
    let result_handle = result.handle;
    result.owned = false;
    drop(result);

    if result_handle != handle {
        // SAFETY: The host transferred ownership and the guest call has ended.
        // A replacement AST owns its source copy and has a separate allocator.
        unsafe { ast_drop(handle) };
    }
    result_handle
}
