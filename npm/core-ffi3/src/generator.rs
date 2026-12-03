use swc_next::js::generator::{
    DeserializeError, GenerateOutput, JsGeneratorConfig as GeneratorConfig, generate_from_parts,
};
use swc_next_allocator::Allocator;
use swc_next_bridge::bridge;
use swc_next_ecma_ast::ffi3::deserialize_delta;
use swc_next_ecma_codegen::generate;

#[bridge(
    ts_args_type = "header: Uint8Array, spans: Uint8Array, kinds: Uint8Array, flags: Uint8Array, payloads: Uint8Array, extra: Uint8Array, strings: Uint8Array, options: number",
    ts_return_type = "string"
)]
/// Internal binding API and binary protocol, not covered by semver. Use a matching SWC Next wrapper.
///
/// # Safety
///
/// The caller must pass valid, immutable section buffers produced by the matching JavaScript encoder.
#[allow(clippy::too_many_arguments)]
pub unsafe fn generate_sync(
    header: &[u8],
    spans: &[u8],
    kinds: &[u8],
    flags: &[u8],
    payloads: &[u8],
    extra: &[u8],
    strings: &[u8],
    options: Option<GeneratorConfig>,
) -> Result<GenerateOutput, DeserializeError> {
    // SAFETY: The caller guarantees valid, immutable encoder sections.
    unsafe {
        generate_from_parts(
            header, spans, kinds, flags, payloads, extra, strings, options,
        )
    }
}

#[bridge(
    ts_args_type = "base: Uint8Array, source: Uint8Array, delta: Uint8Array, options: number",
    ts_return_type = "string"
)]
/// Internal binding API for lazy AST delta generation.
///
/// # Safety
///
/// Buffers must be produced by the matching parser and lazy delta encoder and stay immutable.
pub unsafe fn generate_sync_delta(
    base: &[u8],
    source: &[u8],
    delta: &[u8],
    options: Option<GeneratorConfig>,
) -> Result<GenerateOutput, DeserializeError> {
    let allocator = Allocator::default();
    // SAFETY: The caller guarantees valid, immutable base/source/delta buffers.
    let tree = unsafe { deserialize_delta(base, source, delta, &allocator) }?;
    let result = generate(&tree, options.unwrap_or_default().into());
    Ok(GenerateOutput { code: result.code })
}
