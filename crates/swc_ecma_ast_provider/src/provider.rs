use std::{
    mem::MaybeUninit,
    ptr::{NonNull, with_exposed_provenance},
    slice,
};

use swc_next_allocator::{Allocator, wtf8::Wtf8};
use swc_next_ecma_ast::{ffi::raw as storage, *};

use crate::{
    abi::{ABI_VERSION, DESCRIPTOR_WORDS, Sections},
    allocator::AstArena,
    transfer_input::Input,
    wire::{OptionalWire, Wire, WireDefault, WireWord, pack, wasm_enum},
};

// The AST is dropped before its arena and source buffer. Guest-created ASTs
// borrow the input arena, and the final result takes its ownership.
// The guest passes the box address as an i32. Borrowing exports require a live
// handle and the appropriate shared or exclusive access for the entire call.
struct OwnedAst {
    ctx: AstCtx<'static>,
    arena: Option<AstArena>,
    source: Vec<MaybeUninit<u8>>,
}

impl OwnedAst {
    unsafe fn ast(&self) -> &Ast<'static> {
        unsafe { self.ctx.ast() }
    }

    unsafe fn ast_mut(&mut self) -> &mut Ast<'static> {
        unsafe { self.ctx.ast_mut() }
    }
}

struct ReservedInput {
    input: Input<'static>,
    arena: AstArena,
    source: Vec<MaybeUninit<u8>>,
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
/// A nonzero `previous` must own its arena and have no remaining borrowers.
/// The call consumes this handle.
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
    let (arena, mut source_buffer) = if previous == 0 {
        (AstArena::new(), Vec::new())
    } else {
        // SAFETY: The host transfers ownership of the previous AST.
        let (mut arena, source) = {
            let OwnedAst {
                ctx: _ctx,
                arena,
                source,
            } = *unsafe { Box::from_raw(previous as *mut OwnedAst) };
            (arena.expect("the previous result owns its arena"), source)
        };
        arena.reset();
        (arena, source)
    };
    let source_len = source as usize;
    if source_len > source_buffer.capacity() {
        drop(source_buffer);
        source_buffer = Vec::with_capacity(source_len);
    }
    source_buffer.resize(source_len, MaybeUninit::uninit());
    let source = (
        NonNull::from(source_buffer.as_mut_slice()).cast(),
        source_buffer.len(),
    );
    // SAFETY: The allocator is kept with the input until it is adopted by the AST.
    let input = Input::new(
        unsafe { arena.borrow() },
        nodes as usize,
        extra as usize,
        source,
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
    Box::into_raw(Box::new(ReservedInput {
        input,
        arena,
        source: source_buffer,
    })) as u32
}

/// Builds an AST from the initialized input tables. Returns the owned AST
/// handle and writes its borrowed allocator handle to `allocator`.
///
/// # Safety
///
/// `reserved` must be an owned input handle from `swc_ast_reserve` with all
/// input tables initialized with valid AST data. The call consumes the handle.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_ast_init_from_input_tables(
    reserved: u32,
    root: u32,
    flags: u32,
    allocator: &mut MaybeUninit<u32>,
) -> u32 {
    // SAFETY: The host transfers ownership of the initialized input.
    let ReservedInput {
        input,
        arena,
        source,
    } = *unsafe { Box::from_raw(reserved as *mut ReservedInput) };
    let ctx = unsafe { input.into_ast(root, flags) };
    // SAFETY: The AST owns the arena for the duration of all guest borrows.
    allocator.write(unsafe { arena.borrow() } as *const Allocator as u32);
    Box::into_raw(Box::new(OwnedAst {
        ctx,
        arena: Some(arena),
        source,
    })) as u32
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

macro_rules! count {
    () => {
        0
    };
    ($head:ident $($tail:ident)*) => {
        1 + count!($($tail)*)
    };
}

macro_rules! wasm_node {
    ($node:ident, $builder:ident => $build:ident;
     $($arg:ident: $ty:ty, $getter:ident => $get:ident, $setter:ident => $set:ident;)*) => {
        #[unsafe(no_mangle)]
        unsafe extern "C" fn $build(
            ctx: &mut OwnedAst,
            span: u64,
            fields: *const u64,
            field_count: u32,
        ) -> u32 {
            let field_count = field_count as usize;
            assert!(field_count <= count!($($arg)*));
            // SAFETY: The guest passes a live buffer of `field_count` words
            // for the duration of this call.
            let fields = unsafe { slice::from_raw_parts(fields, field_count) };
            let mut index = 0usize;
            $(
                let $arg = match fields.get(index) {
                    Some(&word) => <$ty>::decode(<$ty as WireWord>::from_word(word)),
                    None => match <$ty as WireDefault>::DEFAULT {
                        Some(raw) => <$ty>::decode(raw),
                        None => panic!(
                            "missing required field `{}` for `{}`",
                            stringify!($arg),
                            stringify!($node)
                        ),
                    },
                };
                index += 1;
            )*
            debug_assert_eq!(index, count!($($arg)*));
            unsafe { ctx.ast_mut() }
                .$builder(Span::decode(span), $($arg),*)
                .encode()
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
unsafe extern "C" fn ast_new_in(ptr: *const u8, len: usize, allocator: u32) -> u32 {
    // SAFETY: The guest passes a UTF-8 source borrow valid until the AST is
    // dropped or its source is rebound during result handoff.
    let source = unsafe { std::str::from_utf8_unchecked(slice::from_raw_parts(ptr, len)) };
    // SAFETY: The guest borrows the live input arena until this AST is dropped
    // or takes ownership of the arena as the transform result.
    let allocator = unsafe { &*with_exposed_provenance::<Allocator>(allocator as usize) };
    let ctx = AstCtx::new(source, allocator);
    Box::into_raw(Box::new(OwnedAst {
        ctx,
        arena: None,
        source: Vec::new(),
    })) as u32
}

/// Consumes the input AST and transfers its arena and source to the result.
///
/// # Safety
///
/// The input must be an owned AST distinct from the replacement, with no
/// remaining guest users. The replacement must borrow the input's arena,
/// use identical source bytes, and still hold a live source borrow.
#[unsafe(no_mangle)]
unsafe extern "C" fn ast_finish_replacement(input: u32, result: &mut OwnedAst) {
    let input = unsafe { Box::from_raw(input as *mut OwnedAst) };
    let ast = unsafe { result.ast_mut() };
    // SAFETY: The source bytes are identical and the result takes ownership
    // of the input buffer before the input is destroyed.
    unsafe { storage::rebind_source(ast, input.ctx.source()) };
    result.arena = input.arena;
    result.source = input.source;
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
unsafe extern "C" fn ast_retain_comments(ctx: &mut OwnedAst, keep: *const u8, len: usize) {
    // SAFETY: The guest supplies one initialized mask byte per live comment,
    // in table order, and keeps the mask alive throughout this call.
    let mut keep = unsafe { slice::from_raw_parts(keep, len) }.iter();
    unsafe { ctx.ast_mut() }.retain_comments(|_| keep.next() == Some(&1));
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ast_set_comment_attachment(ctx: &mut OwnedAst, index: u32, offset: u32) {
    unsafe { storage::set_comment_attachment(ctx.ast_mut(), index as usize, offset) };
}
