use std::{ptr::NonNull, slice};

use swc_next_allocator::{Allocator, wtf8::Wtf8};
use swc_next_ecma_ast::{__private::node_id_from_raw, ffi::raw as storage, *};

use crate::{
    abi::{ABI_VERSION, DESCRIPTOR_WORDS, Sections},
    generated::wasm_walk,
    transfer_input::Input,
    wire::{OptionalWire, Wire, pack, wasm_enum},
};

// The AST borrows from the boxed allocator and is dropped before the allocator.
// The guest passes the box address as an i32. Borrowing exports require a live
// handle and the appropriate shared or exclusive access for the entire call.
struct OwnedAst {
    ctx: AstCtx<'static>,
    allocator: OwnedAllocator,
}

impl OwnedAst {
    unsafe fn ast(&self) -> &Ast<'static> {
        unsafe { self.ctx.ast() }
    }

    unsafe fn ast_mut(&mut self) -> &mut Ast<'static> {
        unsafe { self.ctx.ast_mut() }
    }
}

struct OwnedAllocator(NonNull<Allocator>);

impl OwnedAllocator {
    fn new() -> Self {
        Self(NonNull::from(Box::leak(Box::new(Allocator::new()))))
    }

    /// The caller keeps the allocator alive until all its borrows are dropped.
    unsafe fn borrow(&self) -> &'static Allocator {
        unsafe { self.0.as_ref() }
    }

    fn reset(&mut self) {
        // SAFETY: The previous AST has been dropped.
        unsafe { self.0.as_mut().reset() };
    }
}

impl Drop for OwnedAllocator {
    fn drop(&mut self) {
        // SAFETY: This is the unique owner of the Box allocation.
        drop(unsafe { Box::from_raw(self.0.as_ptr()) });
    }
}

struct ReservedInput {
    input: Input<'static>,
    allocator: OwnedAllocator,
}

fn descriptor(
    root: u32,
    flags: u32,
    tables: impl IntoIterator<Item = (u32, u32)>,
) -> [u32; DESCRIPTOR_WORDS] {
    let mut words = [0; DESCRIPTOR_WORDS];
    words[..2].copy_from_slice(&[root, flags]);
    let (ranges, []) = words[2..].as_chunks_mut::<2>() else {
        unreachable!();
    };
    for (range, (offset, len)) in ranges.iter_mut().zip(tables) {
        *range = [offset, len];
    }
    words
}

#[unsafe(no_mangle)]
extern "C" fn swc_ast_allocate_descriptor() -> u32 {
    Box::into_raw(Box::new([0u32; DESCRIPTOR_WORDS])) as u32
}

/// # Safety
///
/// A nonzero `previous` must be an owned AST handle with no remaining
/// borrowers of its tables. The call consumes this handle.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_ast_reserve(
    previous: u32,
    out: &mut [u32; DESCRIPTOR_WORDS],
    nodes: u32,
    extra: u32,
    source: u32,
    strings: u32,
    comments: u32,
) -> u32 {
    let allocator = if previous == 0 {
        OwnedAllocator::new()
    } else {
        // SAFETY: The host transfers ownership of the previous AST.
        let mut allocator = {
            let OwnedAst {
                ctx: _ctx,
                allocator,
            } = *unsafe { Box::from_raw(previous as *mut OwnedAst) };
            allocator
        };
        allocator.reset();
        allocator
    };
    // SAFETY: The allocator is kept with the input until it is adopted by the AST.
    let arena = unsafe { allocator.borrow() };
    let input = Input::new(
        arena,
        nodes as usize,
        extra as usize,
        source as usize,
        strings as usize,
        comments as usize,
    );
    *out = descriptor(
        0,
        0,
        input
            .tables()
            .into_iter()
            .map(|(ptr, size)| (ptr.as_ptr() as u32, size as u32)),
    );
    Box::into_raw(Box::new(ReservedInput { input, allocator })) as u32
}

/// Builds an AST from the initialized input tables and returns its owned handle.
///
/// # Safety
///
/// `reserved` must be an owned input handle from `swc_ast_reserve` with all
/// input tables initialized with valid AST data. The call consumes the handle.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_ast_init_from_input_tables(reserved: u32, root: u32, flags: u32) -> u32 {
    // SAFETY: The host transfers ownership of the initialized input.
    let ReservedInput { input, allocator } =
        *unsafe { Box::from_raw(reserved as *mut ReservedInput) };
    let ctx = unsafe { input.into_ast(root, flags) };
    Box::into_raw(Box::new(OwnedAst { ctx, allocator })) as u32
}

/// Writes the root, metadata, and table ranges of the result AST into `out`.
///
/// The caller must keep the AST alive while reading the described tables.
#[unsafe(no_mangle)]
extern "C" fn swc_ast_write_result_descriptor(ast: &OwnedAst, out: &mut [u32; DESCRIPTOR_WORDS]) {
    let result = Sections::from_ast(&ast.ctx).expect("plugin must return a program");
    *out = descriptor(
        result.root,
        result.flags,
        result
            .bytes
            .map(|bytes| (bytes.as_ptr() as u32, bytes.len().try_into().unwrap())),
    );
}

#[unsafe(no_mangle)]
extern "C" fn swc_ast_abi() -> u64 {
    ABI_VERSION
}

macro_rules! wasm_node {
    ($node:ident, $builder:ident => $build:ident;
     $($arg:ident: $ty:ty, $getter:ident => $get:ident, $setter:ident => $set:ident;)*) => {
        #[unsafe(no_mangle)]
        unsafe extern "C" fn $build(ctx: &mut OwnedAst, span: u64, $($arg: <$ty as Wire>::Raw),*) -> u32 {
            unsafe { ctx.ast_mut() }.$builder(Span::decode(span), $(<$ty>::decode($arg)),*).encode()
        }

        $(
            #[unsafe(no_mangle)]
            unsafe extern "C" fn $get(ctx: &OwnedAst, node: u32) -> <$ty as Wire>::Raw {
                $node::decode(node).$getter(unsafe { ctx.ast() }).encode()
            }

            #[unsafe(no_mangle)]
            unsafe extern "C" fn $set(ctx: &mut OwnedAst, node: u32, value: <$ty as Wire>::Raw) {
                $node::decode(node).$setter(unsafe { ctx.ast_mut() }, <$ty>::decode(value));
            }
        )*
    };
}

include!("generated/wasm_accessors.rs");

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_walk_nodes(ctx: &OwnedAst, kinds: *const NodeKind, len: usize) -> u64 {
    // SAFETY: The matching guest borrows its node kinds for this call.
    let kinds = unsafe { slice::from_raw_parts(kinds, len) };
    let ast = unsafe { ctx.ast() };
    let mut slots = [u32::MAX; 256];
    for (slot, kind) in kinds.iter().enumerate() {
        slots[*kind as usize] = slot as u32;
    }
    let mut nodes = Vec::new();
    if !kinds.is_empty() {
        wasm_walk::walk(ast, &mut |kind, id| {
            let slot = slots[kind as usize];
            if slot != u32::MAX {
                nodes.push(pack(id.index() as u32, slot));
            }
        });
    }
    let nodes = nodes.into_boxed_slice();
    let len = nodes.len() as u32;
    // The provider uses the guest's global allocator in the same memory.
    pack(Box::into_raw(nodes) as *mut u64 as u32, len)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_root(ctx: &OwnedAst) -> u32 {
    storage::root(unsafe { ctx.ast() })
        .expect("AST has no root")
        .index() as u32
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_set_root(ctx: &mut OwnedAst, node: u32) {
    unsafe { storage::set_root(ctx.ast_mut(), NodeId::from_raw(node)) };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_node_kind(ctx: &OwnedAst, node: u32) -> NodeKind {
    unsafe { storage::node_kind_unchecked(ctx.ast(), NodeId::from_raw(node)) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_kind_slots(ctx: &OwnedAst) -> u64 {
    let (table, len) = storage::kind_slots(unsafe { ctx.ast() });
    // The addresses are offsets within the live box exposed by the handle.
    pack(table.addr() as u32, len.addr() as u32)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_span(ctx: &OwnedAst, node: u32) -> u64 {
    unsafe { storage::span(ctx.ast(), NodeId::from_raw(node)) }.encode()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_set_span(ctx: &mut OwnedAst, node: u32, span: u64) {
    unsafe { storage::set_span(ctx.ast_mut(), NodeId::from_raw(node), Span::decode(span)) };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_node_count(ctx: &OwnedAst) -> u32 {
    unsafe { ctx.ast() }.node_count() as u32
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_extra_count(ctx: &OwnedAst) -> u32 {
    unsafe { ctx.ast() }.extra_data_count() as u32
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_read_list_slot(ctx: &OwnedAst, slot: u32) -> u32 {
    unsafe { storage::read_list_slot(ctx.ast(), ExtraDataId::from_raw(slot)) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_extra_data_start(ctx: &OwnedAst, node: u32) -> u32 {
    unsafe { storage::extra_data_start(ctx.ast(), NodeId::from_raw(node)).index() as u32 }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_write_list_slot(ctx: &mut OwnedAst, slot: u32, node: u32) {
    unsafe { storage::write_list_slot(ctx.ast_mut(), ExtraDataId::from_raw(slot), node) };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_push_list_slot(ctx: &mut OwnedAst, node: u32) {
    unsafe { storage::push_list_slot(ctx.ast_mut(), node) };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_source_type(ctx: &OwnedAst) -> SourceType {
    unsafe { ctx.ast() }.source_type()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_lang(ctx: &OwnedAst) -> Lang {
    unsafe { ctx.ast() }.lang()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_set_metadata(ctx: &mut OwnedAst, source_type: SourceType, lang: Lang) {
    unsafe { ctx.ast_mut() }.set_source_metadata(source_type, lang);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_reserve(ctx: &mut OwnedAst, nodes: u32, extra: u32) {
    unsafe { ctx.ast_mut() }.reserve(nodes as usize, extra as usize);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_truncate(ctx: &mut OwnedAst, nodes: u32, extra: u32) {
    unsafe { ctx.ast_mut().truncate(nodes as usize, extra as usize) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_set_data(ctx: &mut OwnedAst, old: u32, new: u32) {
    unsafe {
        ctx.ast_mut()
            .set_data(NodeId::from_raw(old), NodeId::from_raw(new))
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_replace_data(ctx: &mut OwnedAst, old: u32, new: u32) {
    unsafe {
        storage::replace_node_data(ctx.ast_mut(), NodeId::from_raw(old), NodeId::from_raw(new))
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_new(ptr: *const u8, len: usize) -> u32 {
    // SAFETY: The plugin borrows its source to this call in shared memory.
    let source = std::str::from_utf8(unsafe { slice::from_raw_parts(ptr, len) }).unwrap();
    let allocator = OwnedAllocator::new();
    // SAFETY: The box is stable and stored with the AST.
    let arena = unsafe { allocator.borrow() };
    let ctx = AstCtx::new(arena.alloc_str(source), arena);
    Box::into_raw(Box::new(OwnedAst { ctx, allocator })) as u32
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_drop(ctx: u32) {
    drop(unsafe { Box::from_raw(ctx as *mut OwnedAst) });
}

fn region(bytes: &[u8]) -> u64 {
    pack(bytes.as_ptr() as u32, bytes.len() as u32)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_source(ctx: &OwnedAst) -> u64 {
    region(unsafe { ctx.ast() }.source().as_bytes())
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_get_string(ctx: &OwnedAst, id: u64) -> u64 {
    region(
        unsafe { ctx.ast() }
            .get_wtf8(AstWtf8::decode(id))
            .as_bytes(),
    )
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_add_utf8(ctx: &mut OwnedAst, ptr: *const u8, len: usize) -> u64 {
    // SAFETY: The plugin borrows its string to this call in shared memory.
    let bytes = unsafe { slice::from_raw_parts(ptr, len) };
    unsafe { ctx.ast_mut() }
        .add_utf8(std::str::from_utf8(bytes).unwrap())
        .encode()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_add_wtf8(ctx: &mut OwnedAst, ptr: *const u8, len: usize) -> u64 {
    // SAFETY: The plugin borrows its string to this call in shared memory.
    let bytes = unsafe { slice::from_raw_parts(ptr, len) };
    unsafe { ctx.ast_mut() }
        .add_wtf8(Wtf8::from_bytes(bytes).unwrap())
        .encode()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_comments(ctx: &OwnedAst) -> u64 {
    let comments = unsafe { ctx.ast() }.comments();
    pack(comments.as_ptr() as u32, comments.len() as u32)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_comment_count(ctx: &OwnedAst) -> u32 {
    unsafe { ctx.ast() }.comments().len() as u32
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_comment(ctx: &OwnedAst, index: u32) -> Comment {
    unsafe { ctx.ast() }.comments()[index as usize]
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_push_comment(ctx: &mut OwnedAst, comment: &Comment) {
    unsafe { storage::push_comment(ctx.ast_mut(), *comment) };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_clear_comments(ctx: &mut OwnedAst) {
    unsafe { ctx.ast_mut() }.clear_attached_comments();
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_set_comment_attachment(ctx: &mut OwnedAst, index: u32, offset: u32) {
    unsafe { storage::set_comment_attachment(ctx.ast_mut(), index as usize, offset) };
}
