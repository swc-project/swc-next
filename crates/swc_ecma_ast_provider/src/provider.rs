use std::{
    mem::MaybeUninit,
    ptr::{NonNull, with_exposed_provenance},
    slice,
};

use swc_next_allocator::{Allocator, wtf8::Wtf8};
use swc_next_ecma_ast::{ffi::repr, *};

use crate::{
    abi::{ABI_VERSION, DESCRIPTOR_WORDS, Sections},
    allocator::AstArena,
    transfer_input::Input,
};

#[inline]
fn pack(low: u32, high: u32) -> u64 {
    u64::from(low) | (u64::from(high) << 32)
}

#[inline]
fn unpack(raw: u64) -> (u32, u32) {
    (raw as u32, (raw >> 32) as u32)
}

#[inline]
fn encode_span(span: Span) -> u64 {
    pack(span.start, span.end)
}

#[inline]
fn decode_span(raw: u64) -> Span {
    let (start, end) = unpack(raw);
    Span::new(start, end)
}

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

/// Allocates a reusable descriptor buffer (`[u32; DESCRIPTOR_WORDS]`) in linear memory.
///
/// Called once by the host when instantiating a worker. The same buffer is passed to
/// [`swc_provider_host_prepare_input`] (to receive input section offsets) and
/// [`swc_provider_host_describe_output`] (to read output section offsets) on every transform.
#[unsafe(no_mangle)]
extern "C" fn swc_provider_host_alloc_descriptor() -> u32 {
    Box::into_raw(Box::new([0u32; DESCRIPTOR_WORDS])) as u32
}

/// Prepares linear-memory buffers for the next input AST and reclaims the previous one.
///
/// Called by the **host** at the start of every `transform` (contrast with
/// [`swc_provider_ast_table_reserve`], which is called by a **guest** to grow an already-live AST):
/// 1. If `previous != 0`, drops the previous transform's `OwnedAst` and resets its arena.
/// 2. Allocates uninitialized backing storage for the incoming AST tables (`nodes`, `extra`,
///    `source`, `strings`, `comments`) and writes their 8 `(offset, len)` ranges into `out`.
/// 3. Returns a `ReservedInput` handle that the host must pass to
///    [`swc_provider_host_commit_input`] after copying the table bytes into linear memory.
///
/// # Safety
///
/// A nonzero `previous` must own its arena and have no remaining borrowers.
/// The call consumes this handle.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_host_prepare_input(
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

/// Finalizes a reserved input into a live `OwnedAst` after the host has copied all
/// 8 AST sections into linear memory.
///
/// Returns `pack(ast_handle, arena_handle)` — low 32 bits are the `OwnedAst` handle,
/// high 32 bits are the borrowed transform arena handle — both passed straight to each
/// plugin's `swc_guest_transform(ast, arena)`.
///
/// # Safety
///
/// `reserved` must be an owned input handle from [`swc_provider_host_prepare_input`] with all
/// input tables initialized with valid AST data. The call consumes the handle.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_host_commit_input(reserved: u32, root: u32, flags: u32) -> u64 {
    // SAFETY: The host transfers ownership of the initialized input.
    let ReservedInput {
        input,
        arena,
        source,
    } = *unsafe { Box::from_raw(reserved as *mut ReservedInput) };
    let ctx = unsafe { input.into_ast(root, flags) };
    // SAFETY: The AST owns the arena for the duration of all guest borrows.
    let allocator = unsafe { arena.borrow() } as *const Allocator as u32;
    let ast = Box::into_raw(Box::new(OwnedAst {
        ctx,
        arena: Some(arena),
        source,
    })) as u32;
    pack(ast, allocator)
}

/// Writes the final `OwnedAst`'s `root`, `flags`, and 8 section `(offset, len)` ranges
/// into `out` so the host can copy the transformed tables back out of linear memory.
///
/// Called by the host after the last plugin in the chain returns. The caller must keep
/// `ast` alive while reading the described ranges (it is kept as `previous` until the
/// next [`swc_provider_host_prepare_input`]).
#[unsafe(no_mangle)]
extern "C" fn swc_provider_host_describe_output(
    ast: &OwnedAst,
    out: &mut [u32; DESCRIPTOR_WORDS],
) {
    let result = Sections::from_ast(&ast.ctx).expect("plugin must return a program");
    *out = descriptor(
        result.root,
        result.flags,
        result
            .bytes
            .map(|bytes| (bytes.as_ptr() as u32, bytes.len().try_into().unwrap())),
    );
}

/// Returns [`ABI_VERSION`]. Called once by the host on instantiation to reject
/// incompatible provider/plugin builds.
#[unsafe(no_mangle)]
extern "C" fn swc_provider_host_abi_version() -> u64 {
    ABI_VERSION
}

include!("generated/wasm_accessors.rs");

/// Returns the raw `NodeId` of the AST root (e.g. `Program`). Panics if unset.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_root(ctx: &OwnedAst) -> u32 {
    repr::root(unsafe { ctx.ast() })
        .expect("AST has no root")
        .index() as u32
}

/// Sets the AST root to `node` (raw `NodeId`).
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_set_root(ctx: &mut OwnedAst, node: u32) {
    unsafe { repr::set_root(ctx.ast_mut(), NodeId::from_raw(node)) };
}

/// Queries the [`NodeKind`] of a single node by raw `NodeId`.
///
/// For hot loops, guests prefer [`swc_provider_ast_kind_table_ptrs`] to read the
/// `NodeKind` table directly from linear memory without a function call per node.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_node_kind(ctx: &OwnedAst, node: u32) -> NodeKind {
    unsafe { repr::node_kind_unchecked(ctx.ast(), NodeId::from_raw(node)) }
}

/// Exposes direct linear-memory pointers to `OwnedAst`'s `NodeKind` table header:
/// `pack(table_ptr, len_ptr)`.
///
/// Unlike [`swc_provider_ast_node_kind`], this is called once when wrapping an AST handle
/// so the guest can read `node_kind(id)` and `node_count()` with direct memory loads.
///
/// ```text
/// let (table_ptr, len_ptr) = unpack(swc_provider_ast_kind_table_ptrs(handle));
/// // table_ptr: *const NonNull<NodeKind> (updated automatically if the Vec reallocates)
/// // len_ptr:   *const u32               (live node count)
/// ```
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_kind_table_ptrs(ctx: &OwnedAst) -> u64 {
    let (table, len) = repr::kind_slots(unsafe { ctx.ast() });
    // The addresses are offsets within the live box exposed by the handle.
    pack(table.addr() as u32, len.addr() as u32)
}

/// Returns a node's [`Span`] packed as `pack(start, end)`.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_span(ctx: &OwnedAst, node: u32) -> u64 {
    encode_span(unsafe { repr::span(ctx.ast(), NodeId::from_raw(node)) })
}

/// Sets a node's [`Span`] from `pack(start, end)`.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_set_span(ctx: &mut OwnedAst, node: u32, span: u64) {
    unsafe { repr::set_span(ctx.ast_mut(), NodeId::from_raw(node), decode_span(span)) };
}

/// Returns the number of nodes currently in the AST node table.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_node_count(ctx: &OwnedAst) -> u32 {
    unsafe { ctx.ast() }.node_count() as u32
}

/// Returns the number of `u32` slots currently in the `extra_data` table.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_extra_count(ctx: &OwnedAst) -> u32 {
    unsafe { ctx.ast() }.extra_data_count() as u32
}

/// Reads one `u32` slot at index `slot` from the `extra_data` table (backing `SubRange` lists).
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_extra_read(ctx: &OwnedAst, slot: u32) -> u32 {
    unsafe { repr::read_list_slot(ctx.ast(), ExtraDataId::from_raw(slot)) }
}

/// Returns the starting `ExtraDataId` index of `node`'s out-of-line payload in `extra_data`.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_extra_data_start(ctx: &OwnedAst, node: u32) -> u32 {
    unsafe { repr::extra_data_start(ctx.ast(), NodeId::from_raw(node)).index() as u32 }
}

/// Overwrites the `u32` slot at index `slot` in `extra_data` with `node`.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_extra_write(ctx: &mut OwnedAst, slot: u32, node: u32) {
    unsafe { repr::write_list_slot(ctx.ast_mut(), ExtraDataId::from_raw(slot), node) };
}

/// Appends one `u32` element (`node`) to the end of `extra_data` when building a `SubRange`.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_extra_push(ctx: &mut OwnedAst, node: u32) {
    unsafe { repr::push_list_slot(ctx.ast_mut(), node) };
}

/// Returns the AST's [`SourceType`] (`Script` or `Module`).
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_source_type(ctx: &OwnedAst) -> SourceType {
    unsafe { ctx.ast() }.source_type()
}

/// Returns the AST's [`Lang`] (`Js`, `Jsx`, `Ts`, or `Tsx`).
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_lang(ctx: &OwnedAst) -> Lang {
    unsafe { ctx.ast() }.lang()
}

/// Updates the AST's [`SourceType`] and [`Lang`] metadata.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_set_metadata(
    ctx: &mut OwnedAst,
    source_type: SourceType,
    lang: Lang,
) {
    unsafe { ctx.ast_mut() }.set_source_metadata(source_type, lang);
}

/// Pre-allocates capacity for at least `nodes` additional nodes and `extra` additional
/// `extra_data` slots on a live `OwnedAst`.
///
/// Called by the **guest** during a transform (contrast with
/// [`swc_provider_host_prepare_input`], which is called by the **host** to allocate input
/// transfer buffers before a transform).
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_table_reserve(ctx: &mut OwnedAst, nodes: u32, extra: u32) {
    unsafe { ctx.ast_mut() }.reserve(nodes as usize, extra as usize);
}

/// Truncates the node table to `nodes` entries and `extra_data` to `extra` slots.
///
/// The caller must ensure no live handle or AST edge refers to truncated entries.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_table_truncate(ctx: &mut OwnedAst, nodes: u32, extra: u32) {
    unsafe { ctx.ast_mut().truncate(nodes as usize, extra as usize) }
}

/// Copies node `new`'s kind, flags, and payload into `old`'s `NodeId` slot, leaving `new`
/// in the node table.
///
/// Use [`swc_provider_ast_node_pop_into`] instead when `new` is a freshly created temporary
/// at the end of the node table that should be popped immediately.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_node_copy_data(ctx: &mut OwnedAst, old: u32, new: u32) {
    unsafe {
        ctx.ast_mut()
            .set_data(NodeId::from_raw(old), NodeId::from_raw(new))
    }
}

/// Copies node `new`'s data into `old`'s `NodeId` slot and immediately pops `new` from the
/// end of the node table so no dead temporary node is left behind.
///
/// Contrast with [`swc_provider_ast_node_copy_data`], which keeps `new` in the table.
/// Requires `new` to be unattached and the last entry in the node table.
///
/// ```text
/// // Typical guest pattern:
/// let tmp = ast.expr_numeric_literal(span, ...);          // appended at table tail
/// swc_provider_ast_node_pop_into(ctx, old_expr_id, tmp_id); // overwrites old & pops tmp
/// ```
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_node_pop_into(ctx: &mut OwnedAst, old: u32, new: u32) {
    unsafe { repr::replace_node_data(ctx.ast_mut(), NodeId::from_raw(old), NodeId::from_raw(new)) }
}

/// Creates a new empty `OwnedAst` in the shared transform `allocator` (borrowing, not owning,
/// the arena).
///
/// Used when a guest builds a replacement or scratch AST via `AstCtx::new(source, allocator)`:
/// - If discarded before returning, `Drop` frees it via [`swc_provider_ast_ctx_drop`].
/// - If assigned to `*ctx` to replace the entire input AST, `run_wasm_plugin` hands over the
///   input's arena and source ownership via [`swc_provider_ast_ctx_adopt_replacement`].
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ctx_new(ptr: *const u8, len: usize, allocator: u32) -> u32 {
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

/// Consumes the input AST and transfers its arena and source buffer to `result`.
///
/// Called by `run_wasm_plugin` only when a guest replaced `*ctx` with a brand-new AST
/// created via [`swc_provider_ast_ctx_new`] (in-place transforms return the original handle
/// and never call this):
///
/// ```text
/// fn rebuild<'a>(allocator: &'a Allocator, ctx: &mut AstCtx<'a>) {
///     let mut next = AstCtx::new(ctx.source(), allocator); // calls swc_provider_ast_ctx_new
///     // ... populate `next` ...
///     *ctx = next;
/// }
/// // on return, run_wasm_plugin calls swc_provider_ast_ctx_adopt_replacement(old, new)
/// ```
///
/// # Safety
///
/// The input must be an owned AST distinct from the replacement, with no
/// remaining guest users. The replacement must borrow the input's arena,
/// use identical source bytes, and still hold a live source borrow.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ctx_adopt_replacement(input: u32, result: &mut OwnedAst) {
    let input = unsafe { Box::from_raw(input as *mut OwnedAst) };
    let ast = unsafe { result.ast_mut() };
    // SAFETY: The source bytes are identical and the result takes ownership
    // of the input buffer before the input is destroyed.
    unsafe { repr::rebind_source(ast, input.ctx.source()) };
    result.arena = input.arena;
    result.source = input.source;
}

/// Drops a guest-created temporary `OwnedAst` allocated by [`swc_provider_ast_ctx_new`] that
/// was not returned as the transform result.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ctx_drop(ctx: u32) {
    drop(unsafe { Box::from_raw(ctx as *mut OwnedAst) });
}

fn region(bytes: &[u8]) -> u64 {
    pack(bytes.as_ptr() as u32, bytes.len() as u32)
}

/// Returns the AST's UTF-8 source text slice in linear memory as `pack(ptr, len)`.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_source(ctx: &OwnedAst) -> u64 {
    region(unsafe { ctx.ast() }.source().as_bytes())
}

/// Resolves an interned string handle (`AstUtf8`/`AstWtf8` raw `u64`) to its WTF-8 byte
/// slice in linear memory as `pack(ptr, len)`.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_get_string(ctx: &OwnedAst, id: u64) -> u64 {
    region(unsafe { ctx.ast().get_wtf8(repr::wtf8_from_raw(id)) }.as_bytes())
}

/// Interns a UTF-8 string from linear memory `(ptr, len)` into the AST string table and
/// returns its raw `AstUtf8` handle.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_add_utf8(
    ctx: &mut OwnedAst,
    ptr: *const u8,
    len: usize,
) -> u64 {
    // SAFETY: The plugin borrows its string to this call in shared memory.
    let bytes = unsafe { slice::from_raw_parts(ptr, len) };
    repr::utf8_to_raw(unsafe { ctx.ast_mut() }.add_utf8(std::str::from_utf8(bytes).unwrap()))
}

/// Interns a WTF-8 string from linear memory `(ptr, len)` into the AST string table and
/// returns its raw `AstWtf8` handle.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_add_wtf8(
    ctx: &mut OwnedAst,
    ptr: *const u8,
    len: usize,
) -> u64 {
    // SAFETY: The plugin borrows its string to this call in shared memory.
    let bytes = unsafe { slice::from_raw_parts(ptr, len) };
    repr::wtf8_to_raw(unsafe { ctx.ast_mut() }.add_wtf8(Wtf8::from_bytes(bytes).unwrap()))
}

/// Returns the attached comment table slice in linear memory as `pack(ptr, len)`.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_comments(ctx: &OwnedAst) -> u64 {
    let comments = unsafe { ctx.ast() }.comments();
    pack(comments.as_ptr() as u32, comments.len() as u32)
}

/// Returns the number of attached comments in the AST.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_comment_count(ctx: &OwnedAst) -> u32 {
    unsafe { ctx.ast() }.comments().len() as u32
}

/// Returns the attached [`Comment`] at `index`.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_comment(ctx: &OwnedAst, index: u32) -> Comment {
    unsafe { ctx.ast() }.comments()[index as usize]
}

/// Appends `comment` to the AST's attached comment table.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_push_comment(ctx: &mut OwnedAst, comment: &Comment) {
    unsafe { repr::push_comment(ctx.ast_mut(), *comment) };
}

/// Removes all attached comments from the AST.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_clear_comments(ctx: &mut OwnedAst) {
    unsafe { ctx.ast_mut() }.clear_attached_comments();
}

/// Filters attached comments in place using a byte mask `(keep, len)` in table order
/// (`1` = keep, any other byte = drop).
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_retain_comments(
    ctx: &mut OwnedAst,
    keep: *const u8,
    len: usize,
) {
    // SAFETY: The guest supplies one initialized mask byte per live comment,
    // in table order, and keeps the mask alive throughout this call.
    let mut keep = unsafe { slice::from_raw_parts(keep, len) }.iter();
    unsafe { ctx.ast_mut() }.retain_comments(|_| keep.next() == Some(&1));
}

/// Updates the source byte attachment `offset` of the comment at `index`.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_set_comment_attachment(
    ctx: &mut OwnedAst,
    index: u32,
    offset: u32,
) {
    unsafe { repr::set_comment_attachment(ctx.ast_mut(), index as usize, offset) };
}
