//! Guest-side WebAssembly ABI declarations for the SWC AST provider.

use std::slice;

use crate::{Comment, Lang, SourceType, Span};

#[inline]
pub(super) fn pack(low: u32, high: u32) -> u64 {
    u64::from(low) | (u64::from(high) << 32)
}

#[inline]
pub(super) fn unpack(raw: u64) -> (u32, u32) {
    (raw as u32, (raw >> 32) as u32)
}

#[inline]
pub(super) fn encode_span(span: Span) -> u64 {
    pack(span.start, span.end)
}

#[inline]
pub(super) fn decode_span(raw: u64) -> Span {
    let (start, end) = unpack(raw);
    Span::new(start, end)
}

// Guest -> Provider AST imports linked from `swc_next_ecma_ast_provider`.
//
// `input` is a provider `Input` handle; `u64` return values pack two `u32`s
// (`low = raw as u32`, `high = (raw >> 32) as u32`) for `(ptr, len)` slices,
// `(start, end)` spans, or `(table_ptr, len_ptr)` pairs.
// See `crates/swc_ecma_ast_provider/src/provider.rs` for full per-function docs.
#[link(wasm_import_module = "swc_ast")]
unsafe extern "C" {
    // Root & node metadata
    pub(super) fn swc_provider_ast_root(ctx: u32) -> u32;
    pub(super) fn swc_provider_ast_set_root(ctx: u32, node: u32);
    pub(super) fn swc_provider_ast_kind_table_ptrs(ctx: u32) -> u64;
    pub(super) fn swc_provider_ast_span(ctx: u32, node: u32) -> u64;
    pub(super) fn swc_provider_ast_set_span(ctx: u32, node: u32, span: u64);
    pub(super) fn swc_provider_ast_source_type(ctx: u32) -> SourceType;
    pub(super) fn swc_provider_ast_lang(ctx: u32) -> Lang;
    pub(super) fn swc_provider_ast_set_metadata(ctx: u32, source_type: SourceType, lang: Lang);

    // Table lengths, capacity, ExtraData/SubRange slots, and in-place node replacement
    pub(super) fn swc_provider_ast_extra_count(ctx: u32) -> u32;
    pub(super) fn swc_provider_ast_extra_read(ctx: u32, slot: u32) -> u32;
    pub(super) fn swc_provider_ast_extra_data_start(ctx: u32, node: u32) -> u32;
    pub(super) fn swc_provider_ast_extra_write(ctx: u32, slot: u32, node: u32);
    pub(super) fn swc_provider_ast_extra_push(ctx: u32, node: u32);
    pub(super) fn swc_provider_ast_table_reserve(ctx: u32, nodes: u32, extra: u32);
    pub(super) fn swc_provider_ast_table_truncate(ctx: u32, nodes: u32, extra: u32);
    pub(super) fn swc_provider_ast_node_copy_data(ctx: u32, old: u32, new: u32);
    pub(super) fn swc_provider_ast_node_pop_into(ctx: u32, old: u32, new: u32);

    // Input lifecycle, metadata, and diagnostics
    pub(super) fn swc_provider_input_split(input: u32) -> u64;
    pub(super) fn swc_provider_metadata_get_filename(input: u32) -> u64;
    pub(super) fn swc_provider_diagnostic_push(input: u32, diagnostic: u64);

    // Guest-created AST lifecycle & whole-AST replacement handoff
    pub(super) fn swc_provider_ast_ctx_new(ptr: *const u8, len: usize, allocator: u32) -> u32;
    pub(super) fn swc_provider_ast_drop(ast: u32);
    pub(super) fn swc_provider_ast_ctx_adopt_replacement(input: u32, result: u32);

    // Source text & interned strings
    pub(super) fn swc_provider_ast_source(ctx: u32) -> u64;
    pub(super) fn swc_provider_ast_get_string(ctx: u32, id: u64) -> u64;
    pub(super) fn swc_provider_ast_add_utf8(ctx: u32, ptr: *const u8, len: usize) -> u64;
    pub(super) fn swc_provider_ast_add_wtf8(ctx: u32, ptr: *const u8, len: usize) -> u64;

    // Attached comments
    pub(super) fn swc_provider_ast_comments(ctx: u32) -> u64;
    pub(super) fn swc_provider_ast_comment_count(ctx: u32) -> u32;
    pub(super) fn swc_provider_ast_comment(ctx: u32, index: u32) -> Comment;
    pub(super) fn swc_provider_ast_push_comment(ctx: u32, comment: &Comment);
    pub(super) fn swc_provider_ast_clear_comments(ctx: u32);
    pub(super) fn swc_provider_ast_retain_comments(ctx: u32, keep: *const u8, len: usize);
    pub(super) fn swc_provider_ast_set_comment_attachment(ctx: u32, index: u32, offset: u32);
}

#[link(wasm_import_module = "env")]
unsafe extern "C" {
    #[link_name = "swc_plugin_get_options"]
    fn swc_plugin_get_options(index: u32) -> u64;
}

/// Returns the options string configured for this plugin in the current instance.
///
/// The argument is rewritten to the plugin index during relinking.
pub fn get() -> &'static str {
    static OPTIONS: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    OPTIONS.get_or_init(|| unsafe {
        let (ptr, len) = unpack(swc_plugin_get_options(0));
        if len == 0 {
            return "";
        }
        let bytes = slice::from_raw_parts(ptr as *const u8, len as usize);
        std::str::from_utf8_unchecked(bytes)
    })
}
