//! Internal native/Wasm transform bindings, wrapped by the public JavaScript API.
//!
//! These low-level APIs and binary protocols do not follow semantic versioning
//! and may change in any release. Use matching JavaScript wrappers and codecs.

#[cfg(not(target_family = "wasm"))]
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[cfg(target_family = "wasm")]
use swc_next::js::transformer::bridge::transform_to_buffer_with_plugins;
#[cfg(target_family = "wasm")]
use swc_next_bridge::bridge;
#[cfg(not(target_family = "wasm"))]
use swc_next_bridge::{napi, napi_derive::napi};

#[cfg(target_family = "wasm")]
#[bridge(
    ts_args_type = "source: Uint8Array, sourceUtf16Len: number, options: Uint8Array, pluginPlan?: Uint8Array, pluginCallback?: (passIndex: number, ast: Uint8Array, semantic?: Uint8Array) => Uint8Array"
)]
/// Internal binding API and binary protocol, not covered by semver. Use a matching SWC Next wrapper.
///
/// # Safety
/// `source` must be valid UTF-8 and `source_utf16_len` must match its UTF-16 length.
/// When `plugin_plan` is non-empty, `plugin_callback` must return a matching AST transfer
/// encoded with that same original source.
pub unsafe fn transform_sync(
    source: &[u8],
    source_utf16_len: u32,
    options: &[u8],
    plugin_plan: &[u8],
) -> Result<Vec<u8>, String> {
    unsafe { transform_to_buffer_with_plugins(source, source_utf16_len, options, plugin_plan) }
}

#[cfg(not(target_family = "wasm"))]
#[napi(
    js_name = "transformSync",
    ts_args_type = "source: Uint8Array, sourceUtf16Len: number, options: Uint8Array, pluginPlan?: Uint8Array, pluginCallback?: (passIndex: number, ast: Uint8Array, semantic?: Uint8Array) => Uint8Array",
    ts_return_type = "string | [string, string, Array<string>] | Uint8Array"
)]
/// Internal binding API and binary protocol, not covered by semver. Use a matching SWC Next wrapper.
///
/// # Safety
/// `source` must be valid UTF-8 and `source_utf16_len` must match its UTF-16 length.
/// When `plugin_plan` is non-empty, `plugin_callback` must return a matching AST transfer
/// encoded with that same original source.
pub unsafe fn transform_sync<'env>(
    env: napi::Env,
    source: swc_next_bridge::NativeBytes<'_>,
    source_utf16_len: u32,
    options: swc_next_bridge::NativeBytes<'_>,
    plugin_plan: Option<swc_next_bridge::NativeBytes<'_>>,
    plugin_callback: Option<swc_next::js::transformer::bridge::JsPluginCallback<'env>>,
) -> napi::Result<swc_next::js::transformer::bridge::NodeTransformOutput> {
    unsafe {
        swc_next::js::transformer::bridge::transform_to_node_output_with_plugins(
            &env,
            &source,
            source_utf16_len,
            &options,
            plugin_plan.as_deref(),
            plugin_callback,
        )
    }
}
