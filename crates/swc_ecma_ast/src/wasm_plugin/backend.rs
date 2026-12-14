//! Rust wrappers for the SWC AST provider's Wasm exports.

use std::{
    cell::OnceCell,
    marker::PhantomData,
    mem::MaybeUninit,
    ptr::{NonNull, with_exposed_provenance},
    slice,
};

use swc_next_allocator::{
    Allocator, IndexSlice, hash_map::HashMap as ArenaHashMap, vec::ArenaVec, wtf8::Wtf8,
};

use crate::{brand::Brand, node_id::SubRangeNode, *};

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
    fn ast_new_in(ptr: *const u8, len: usize, allocator: u32) -> u32;
    fn swc_ast_init_from_input_tables(
        reserved: u32,
        root: u32,
        flags: u32,
        allocator: *mut Allocator,
    ) -> u32;
    fn swc_ast_write_result_descriptor(ast: u32, descriptor: u32);
    fn ast_finish_replacement(input: u32, result: u32);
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
    fn ast_retain_comments(ctx: u32, keep: *const u8, len: usize);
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
    comment_table: OnceCell<*const [Comment]>,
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
            (kinds[slot as usize], NodeId::new(id))
        })
    }

    fn root_node_id(&self) -> NodeId<B> {
        unsafe { NodeId::new(ast_root(self.handle)) }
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
        self.comment_table.take();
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

    /// Returns attached comments in source order.
    pub fn comments(&self) -> &[Comment] {
        let &comments = self.comment_table.get_or_init(|| {
            let (ptr, len) = unpack(unsafe { ast_comments(self.handle) });
            if len == 0 {
                return &[];
            }
            std::ptr::slice_from_raw_parts(with_exposed_provenance(ptr as usize), len as usize)
        });
        // SAFETY: The provider table lives for this borrow of the AST. Comment
        // mutations require exclusive access and invalidate the cached pointer.
        unsafe { &*comments }
    }

    /// Retains only attached comments matching `predicate`, preserving source order.
    pub fn retain_comments(&mut self, mut predicate: impl FnMut(&Comment) -> bool) {
        let keep: Vec<u8> = self
            .comments()
            .iter()
            .map(|comment| u8::from(predicate(comment)))
            .collect();
        if keep.contains(&0) {
            self.comment_table.take();
            // SAFETY: The mask has one entry per comment in provider order.
            unsafe { ast_retain_comments(self.handle, keep.as_ptr(), keep.len()) };
        }
    }

    fn comment_at(&self, index: u32) -> Comment {
        unsafe { ast_comment(self.handle, index) }
    }

    pub fn retarget_comments(
        &mut self,
        mut retarget: impl FnMut(CommentPosition, u32) -> Option<u32>,
    ) {
        self.comment_table.take();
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
            // SAFETY: Guest-created ASTs cache the caller's source at creation.
            // The provider owns the primary AST's UTF-8 source for this call.
            unsafe { std::str::from_utf8_unchecked(read_bytes(ast_source(self.handle))) }
        })
    }

    pub fn add_utf8(&mut self, value: &str) -> AstUtf8<B> {
        AstUtf8::decode(unsafe { ast_add_utf8(self.handle, value.as_ptr(), value.len()) })
    }

    pub fn add_wtf8(&mut self, value: &Wtf8) -> AstWtf8<B> {
        let bytes = value.as_bytes();
        AstWtf8::decode(unsafe { ast_add_wtf8(self.handle, bytes.as_ptr(), bytes.len()) })
    }

    /// Borrows immutable string bytes for the source/allocator lifetime.
    /// The reference remains valid when strings are added or the AST is dropped.
    pub fn get_utf8(&self, id: AstUtf8<B>) -> &'a str {
        // SAFETY: A valid AstUtf8 handle refers to UTF-8 bytes in this AST.
        unsafe { std::str::from_utf8_unchecked(self.string_bytes(id.into())) }
    }

    /// Borrows immutable string bytes for the source/allocator lifetime.
    /// The reference remains valid when strings are added or the AST is dropped.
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
        // SAFETY: The provider arena keeps the primary AST's bytes alive for
        // the call. Pooled strings in a guest-created AST are allocated in the
        // caller's arena. The only other bytes returned here come from the
        // primary source, since guest-created ASTs already cache their source.
        unsafe { read_bytes(ast_get_string(self.handle, id.encode())) }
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

    /// Returns the kind column of the node table, indexed by raw [`NodeId`].
    #[inline]
    pub fn node_kinds(&self) -> &IndexSlice<NodeId, [NodeKind]> {
        // SAFETY: The provider keeps one initialized kind per stored node.
        // The returned borrow prevents mutation or destruction of the AST.
        let kinds =
            unsafe { slice::from_raw_parts(self.kinds.table.read().as_ptr(), self.node_count()) };
        IndexSlice::new(kinds)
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
        let handle =
            unsafe { ast_new_in(source.as_ptr(), source.len(), allocator.provider_handle()) };
        Self {
            handle,
            kinds: unsafe { KindSlots::for_handle(handle) },
            owned: true,
            allocator,
            source: OnceCell::from(source),
            comment_table: OnceCell::new(),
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

/// The nonempty region must contain immutable bytes that live for `'a`.
unsafe fn read_bytes<'a>(region: u64) -> &'a [u8] {
    let (ptr, len) = unpack(region);
    if len == 0 {
        return &[];
    }
    unsafe { slice::from_raw_parts(with_exposed_provenance(ptr as usize), len as usize) }
}

/// Consumes the reserved input and writes the result descriptor. Returns the
/// owned AST handle to the host.
///
/// # Safety
///
/// `reserved_input` must be a live reserved input with valid initialized AST
/// tables, root, and metadata. `result_descriptor` must point to writable
/// storage allocated by the provider for the host's result descriptor.
#[doc(hidden)]
pub unsafe fn run(
    reserved_input: u32,
    root: u32,
    flags: u32,
    result_descriptor: u32,
    transform: for<'a> fn(&'a Allocator, &mut AstCtx<'a>),
) -> u32 {
    let mut allocator = MaybeUninit::uninit();
    let handle = unsafe {
        swc_ast_init_from_input_tables(reserved_input, root, flags, allocator.as_mut_ptr())
    };
    // SAFETY: The provider initializes the transparent allocator handle on return.
    let allocator = unsafe { allocator.assume_init() };
    let mut ctx = AstCtx::from(Ast {
        handle,
        kinds: unsafe { KindSlots::for_handle(handle) },
        owned: false,
        allocator: &allocator,
        source: OnceCell::new(),
        comment_table: OnceCell::new(),
        _brand: PhantomData,
    });
    transform(&allocator, &mut ctx);

    // SAFETY: The transform preserves the AST's handle invariants.
    let mut result = unsafe { ctx.into_ast() };
    let result_handle = result.handle;
    let replaced = result.owned;
    result.owned = false;
    drop(result);

    if replaced {
        // SAFETY: The transform has ended. The input is distinct from the
        // replacement, which preserves the source and still has live borrows.
        unsafe { ast_finish_replacement(handle, result_handle) };
    }
    // SAFETY: The provider owns the result and the host supplied descriptor storage.
    unsafe { swc_ast_write_result_descriptor(result_handle, result_descriptor) };
    result_handle
}
