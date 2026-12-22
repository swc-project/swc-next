use std::{ptr::with_exposed_provenance, slice};

use swc_next_allocator::{Allocator, wtf8::Wtf8};
use swc_next_ecma_ast::{ffi::repr, *};

use crate::{
    abi::ABI_VERSION,
    transfer_input::{Input, drop_ast_handle},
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
// The guest passes the input address as an i32. Borrowing exports require a live
// handle and the appropriate shared or exclusive access for the entire call.

/// Allocates a provider input object and returns its address in linear memory.
#[unsafe(no_mangle)]
extern "C" fn swc_provider_host_input_alloc() -> u32 {
    Box::into_raw(Box::new(Input::new())) as u32
}

/// Allocates the AST storage for `input` and publishes its section buffers in
/// the input header.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_host_prepare_input_ast(
    input: &mut Input,
    nodes: u32,
    extra: u32,
    source: u32,
    strings: u32,
    comments: u32,
    root: u32,
    flags: u32,
) {
    input.prepare_ast(
        nodes as usize,
        extra as usize,
        source as usize,
        strings as usize,
        comments as usize,
        root,
        flags,
    );
}

/// Allocates the metadata storage for `input` and publishes its filename and
/// diagnostics buffers in the input header.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_host_prepare_input_metadata(
    input: &mut Input,
    filename_len: u32,
) {
    input.prepare_metadata(filename_len as usize);
}

/// Commits the prepared input AST from the host-written buffers.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_input_commit(input: &mut Input) {
    input.commit();
}

/// Returns `pack(ast_handle, arena_handle)` for the guest transform.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_input_split(input: &mut Input) -> u64 {
    let (ast, arena) = input.split();
    pack(ast, arena)
}

/// Refreshes the host-visible AST and diagnostics regions after a transform.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_input_sync(input: &mut Input) {
    input.sync_header();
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
unsafe extern "C" fn swc_provider_ast_root(ctx: &Ast<'static>) -> u32 {
    repr::root(ctx).expect("AST has no root").index() as u32
}

/// Sets the AST root to `node` (raw `NodeId`).
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_set_root(ctx: &mut Ast<'static>, node: u32) {
    unsafe { repr::set_root(ctx, NodeId::from_raw(node)) };
}

/// Queries the [`NodeKind`] of a single node by raw `NodeId`.
///
/// For hot loops, guests prefer [`swc_provider_ast_kind_table_ptrs`] to read the
/// `NodeKind` table directly from linear memory without a function call per node.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_node_kind(ctx: &Ast<'static>, node: u32) -> NodeKind {
    unsafe { repr::node_kind_unchecked(ctx, NodeId::from_raw(node)) }
}

/// Exposes direct linear-memory pointers to `Input`'s `NodeKind` table header:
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
unsafe extern "C" fn swc_provider_ast_kind_table_ptrs(ctx: &Ast<'static>) -> u64 {
    let (table, len) = repr::kind_slots(ctx);
    // The addresses are offsets within the live box exposed by the handle.
    pack(table.addr() as u32, len.addr() as u32)
}

/// Returns a node's [`Span`] packed as `pack(start, end)`.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_span(ctx: &Ast<'static>, node: u32) -> u64 {
    encode_span(unsafe { repr::span(ctx, NodeId::from_raw(node)) })
}

/// Sets a node's [`Span`] from `pack(start, end)`.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_set_span(ctx: &mut Ast<'static>, node: u32, span: u64) {
    unsafe { repr::set_span(ctx, NodeId::from_raw(node), decode_span(span)) };
}

/// Returns the number of nodes currently in the AST node table.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_node_count(ctx: &Ast<'static>) -> u32 {
    ctx.node_count() as u32
}

/// Returns the number of `u32` slots currently in the `extra_data` table.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_extra_count(ctx: &Ast<'static>) -> u32 {
    ctx.extra_data_count() as u32
}

/// Reads one `u32` slot at index `slot` from the `extra_data` table (backing `SubRange` lists).
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_extra_read(ctx: &Ast<'static>, slot: u32) -> u32 {
    unsafe { repr::read_list_slot(ctx, ExtraDataId::from_raw(slot)) }
}

/// Returns the starting `ExtraDataId` index of `node`'s out-of-line payload in `extra_data`.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_extra_data_start(ctx: &Ast<'static>, node: u32) -> u32 {
    unsafe { repr::extra_data_start(ctx, NodeId::from_raw(node)).index() as u32 }
}

/// Overwrites the `u32` slot at index `slot` in `extra_data` with `node`.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_extra_write(ctx: &mut Ast<'static>, slot: u32, node: u32) {
    unsafe { repr::write_list_slot(ctx, ExtraDataId::from_raw(slot), node) };
}

/// Appends one `u32` element (`node`) to the end of `extra_data` when building a `SubRange`.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_extra_push(ctx: &mut Ast<'static>, node: u32) {
    unsafe { repr::push_list_slot(ctx, node) };
}

/// Returns the AST's [`SourceType`] (`Script` or `Module`).
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_source_type(ctx: &Ast<'static>) -> SourceType {
    ctx.source_type()
}

/// Returns the AST's [`Lang`] (`Js`, `Jsx`, `Ts`, or `Tsx`).
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_lang(ctx: &Ast<'static>) -> Lang {
    ctx.lang()
}

/// Updates the AST's [`SourceType`] and [`Lang`] metadata.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_set_metadata(
    ctx: &mut Ast<'static>,
    source_type: SourceType,
    lang: Lang,
) {
    ctx.set_source_metadata(source_type, lang);
}

/// Pre-allocates capacity for at least `nodes` additional nodes and `extra` additional
/// `extra_data` slots on a live `Input`.
///
/// Called by the **guest** during a transform (contrast with
/// [`swc_provider_host_prepare_input_ast`], which is called by the **host** to allocate input
/// transfer buffers before a transform).
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_table_reserve(
    ctx: &mut Ast<'static>,
    nodes: u32,
    extra: u32,
) {
    ctx.reserve(nodes as usize, extra as usize);
}

/// Truncates the node table to `nodes` entries and `extra_data` to `extra` slots.
///
/// The caller must ensure no live handle or AST edge refers to truncated entries.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_table_truncate(
    ctx: &mut Ast<'static>,
    nodes: u32,
    extra: u32,
) {
    unsafe { ctx.truncate(nodes as usize, extra as usize) };
}

/// Copies node `new`'s kind, flags, and payload into `old`'s `NodeId` slot, leaving `new`
/// in the node table.
///
/// Use [`swc_provider_ast_node_pop_into`] instead when `new` is a freshly created temporary
/// at the end of the node table that should be popped immediately.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_node_copy_data(ctx: &mut Ast<'static>, old: u32, new: u32) {
    unsafe { ctx.set_data(NodeId::from_raw(old), NodeId::from_raw(new)) };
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
unsafe extern "C" fn swc_provider_ast_node_pop_into(ctx: &mut Ast<'static>, old: u32, new: u32) {
    unsafe { repr::replace_node_data(ctx, NodeId::from_raw(old), NodeId::from_raw(new)) };
}

/// Creates a new replacement AST in the shared transform `allocator`
/// (borrowing, not owning, the arena).
///
/// Used when a guest builds a replacement or scratch AST via `AstCtx::new(source, allocator)`:
/// - If discarded before returning, `Drop` frees it via [`swc_provider_ast_drop`].
/// - If assigned to `*ctx` to replace the entire input AST, `run_wasm_plugin` hands over the
///   AST via [`swc_provider_ast_ctx_adopt_replacement`].
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ctx_new(ptr: *const u8, len: usize, allocator: u32) -> u32 {
    // SAFETY: The guest passes a UTF-8 source borrow valid until the AST is dropped.
    let source = unsafe { std::str::from_utf8_unchecked(slice::from_raw_parts(ptr, len)) };
    // SAFETY: The guest borrows the live input arena until this AST is dropped
    // or takes ownership of the arena as the transform result.
    let allocator = unsafe { &*with_exposed_provenance::<Allocator>(allocator as usize) };
    let ctx = AstCtx::new(source, allocator);
    let ast = unsafe { ctx.into_ast() };
    let slot = allocator.alloc(repr::UninitAst::from_ast(ast));
    slot as *mut repr::UninitAst as u32
}

/// Replaces the input AST's contents with a guest-created replacement in place,
/// keeping the input handle address stable.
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
/// // and keeps returning `old`.
/// ```
///
/// # Safety
///
/// The input must be an owned AST distinct from the replacement, with no
/// remaining guest users. The replacement must borrow the input's arena,
/// reuse the input's source storage, and still hold a live source borrow.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ctx_adopt_replacement(input: u32, result: u32) {
    let mut input = unsafe { Box::from_raw(input as *mut Input) };
    let result = unsafe { (result as *const repr::UninitAst).read() };
    input.adopt_replacement(result);
    let _ = Box::into_raw(input);
}

/// Drops an AST allocated by [`swc_provider_ast_ctx_new`].
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_drop(ast: u32) {
    unsafe { drop_ast_handle(ast) };
}

/// Drops an `Input` allocated by [`swc_provider_host_input_alloc`], releasing
/// its AST and all metadata allocations.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_host_input_drop(input: u32) {
    let mut input = unsafe { Box::from_raw(input as *mut Input) };
    input.drop_ast();
    drop(input);
}

fn region(bytes: &[u8]) -> u64 {
    pack(bytes.as_ptr() as u32, bytes.len() as u32)
}

/// Returns the input's filename as a `(ptr, len)` region in linear memory.
#[unsafe(no_mangle)]
extern "C" fn swc_provider_metadata_get_filename(input: &Input) -> u64 {
    region(input.filename().as_bytes())
}

/// Appends a serialized JSON diagnostic line to the input's diagnostics string.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_diagnostic_push(input: &mut Input, diagnostic: u64) {
    let (ptr, len) = unpack(diagnostic);
    if len == 0 {
        return;
    }
    // SAFETY: The guest passes a UTF-8 JSON line valid for this call.
    let bytes =
        unsafe { slice::from_raw_parts(with_exposed_provenance::<u8>(ptr as usize), len as usize) };
    let line = std::str::from_utf8(bytes).expect("diagnostic must be valid UTF-8");
    input.push_diagnostic(line);
}

/// Returns the AST's UTF-8 source text slice in linear memory as `pack(ptr, len)`.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_source(ctx: &Ast<'static>) -> u64 {
    region(ctx.source().as_bytes())
}

/// Resolves an interned string handle (`AstUtf8`/`AstWtf8` raw `u64`) to its WTF-8 byte
/// slice in linear memory as `pack(ptr, len)`.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_get_string(ctx: &Ast<'static>, id: u64) -> u64 {
    region(unsafe { ctx.get_wtf8(repr::wtf8_from_raw(id)) }.as_bytes())
}

/// Interns a UTF-8 string from linear memory `(ptr, len)` into the AST string table and
/// returns its raw `AstUtf8` handle.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_add_utf8(
    ctx: &mut Ast<'static>,
    ptr: *const u8,
    len: usize,
) -> u64 {
    // SAFETY: The plugin borrows its string to this call in shared memory.
    let bytes = unsafe { slice::from_raw_parts(ptr, len) };
    let result = repr::utf8_to_raw(ctx.add_utf8(std::str::from_utf8(bytes).unwrap()));
    result
}

/// Interns a WTF-8 string from linear memory `(ptr, len)` into the AST string table and
/// returns its raw `AstWtf8` handle.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_add_wtf8(
    ctx: &mut Ast<'static>,
    ptr: *const u8,
    len: usize,
) -> u64 {
    // SAFETY: The plugin borrows its string to this call in shared memory.
    let bytes = unsafe { slice::from_raw_parts(ptr, len) };
    let result = repr::wtf8_to_raw(ctx.add_wtf8(Wtf8::from_bytes(bytes).unwrap()));
    result
}

/// Returns the attached comment table slice in linear memory as `pack(ptr, len)`.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_comments(ctx: &Ast<'static>) -> u64 {
    let comments = ctx.comments();
    pack(comments.as_ptr() as u32, comments.len() as u32)
}

/// Returns the number of attached comments in the AST.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_comment_count(ctx: &Ast<'static>) -> u32 {
    ctx.comments().len() as u32
}

/// Returns the attached [`Comment`] at `index`.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_comment(ctx: &Ast<'static>, index: u32) -> Comment {
    ctx.comments()[index as usize]
}

/// Appends `comment` to the AST's attached comment table.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_push_comment(ctx: &mut Ast<'static>, comment: &Comment) {
    unsafe { repr::push_comment(ctx, *comment) };
}

/// Removes all attached comments from the AST.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_clear_comments(ctx: &mut Ast<'static>) {
    ctx.clear_attached_comments();
}

/// Filters attached comments in place using a byte mask `(keep, len)` in table order
/// (`1` = keep, any other byte = drop).
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_retain_comments(
    ctx: &mut Ast<'static>,
    keep: *const u8,
    len: usize,
) {
    // SAFETY: The guest supplies one initialized mask byte per live comment,
    // in table order, and keeps the mask alive throughout this call.
    let mut keep = unsafe { slice::from_raw_parts(keep, len) }.iter();
    ctx.retain_comments(|_| keep.next() == Some(&1));
}

/// Updates the source byte attachment `offset` of the comment at `index`.
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_set_comment_attachment(
    ctx: &mut Ast<'static>,
    index: u32,
    offset: u32,
) {
    unsafe { repr::set_comment_attachment(ctx, index as usize, offset) };
}

#[link(wasm_import_module = "env")]
unsafe extern "C" {
    #[link_name = "swc_plugin_get_options"]
    fn swc_plugin_get_options_import(index: u32) -> u64;
}

/// Reserves the host options import slot in the provider function index space.
#[unsafe(no_mangle)]
extern "C" fn swc_provider_plugin_options_import(index: u32) -> u64 {
    unsafe { swc_plugin_get_options_import(index) }
}
