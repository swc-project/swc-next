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
    ts_args_type = "source: Uint8Array, sourceUtf16Len: number, options: Uint8Array, pluginPlan?: Uint8Array, pluginCallback?: (passIndex: number, ast: Uint8Array, semantic?: Uint8Array) => Uint8Array, wasmInstances?: object[]"
)]
/// Internal binding API and binary protocol, not covered by semver. Use a matching SWC Next wrapper.
///
/// # Safety
/// `source` must be valid UTF-8 and `source_utf16_len` must match its UTF-16 length.
/// For JS passes, the callback must return a matching AST transfer encoded with the same source.
/// `wasm_instances` is the binding's table of live instance pointers, not part of the pass plan.
pub unsafe fn transform_sync(
    source: &[u8],
    source_utf16_len: u32,
    options: &[u8],
    plugin_plan: &[u8],
    wasm_instances: &[u8],
) -> Result<Vec<u8>, String> {
    unsafe {
        transform_to_buffer_with_plugins(
            source,
            source_utf16_len,
            options,
            plugin_plan,
            wasm_instances,
        )
    }
}

#[cfg(not(target_family = "wasm"))]
#[napi(
    js_name = "transformSync",
    ts_args_type = "source: Uint8Array, sourceUtf16Len: number, options: Uint8Array, pluginPlan?: Uint8Array, pluginCallback?: (passIndex: number, ast: Uint8Array, semantic?: Uint8Array) => Uint8Array, wasmInstances?: object[]",
    ts_return_type = "string | [string, string, Array<string>] | Uint8Array"
)]
/// Internal binding API and binary protocol, not covered by semver. Use a matching SWC Next wrapper.
///
/// # Safety
/// `source` must be valid UTF-8 and `source_utf16_len` must match its UTF-16 length.
/// For JS passes, the callback must return a matching AST transfer encoded with the same source.
pub unsafe fn transform_sync<'env>(
    env: napi::Env,
    source: swc_next_bridge::NativeBytes<'_>,
    source_utf16_len: u32,
    options: swc_next_bridge::NativeBytes<'_>,
    plugin_plan: Option<swc_next_bridge::NativeBytes<'_>>,
    plugin_callback: Option<swc_next::js::transformer::bridge::JsPluginCallback<'env>>,
    wasm_instances: Option<Vec<napi::JsExternal<'env>>>,
) -> napi::Result<swc_next::js::transformer::bridge::NodeTransformOutput> {
    unsafe {
        swc_next::js::transformer::bridge::transform_to_node_output_with_plugins(
            &env,
            &source,
            source_utf16_len,
            &options,
            plugin_plan.as_deref(),
            plugin_callback,
            wasm_instances.as_deref().unwrap_or_default(),
        )
    }
}

#[cfg(target_endian = "little")]
pub mod wasm_plugins {
    use super::*;
    use swc_next::js::transformer::bridge::wasm_plugins as loader;

    #[cfg(target_family = "wasm")]
    #[bridge]
    /// # Safety
    /// Every source must be a trusted PIC plugin built against the matching SDK.
    pub unsafe fn load_wasm_plugins(sources: &[u8], layout: String) -> Result<u32, String> {
        unsafe { loader::PluginRunner::load_wasm_plugins(sources, &layout) }
    }

    #[cfg(not(target_family = "wasm"))]
    #[napi(
        ts_args_type = "sources: Uint8Array, layout: string, instantiate: (bytes: Uint8Array, options: string[]) => Promise<{ readonly exports: object }>",
        ts_return_type = "Promise<object>"
    )]
    /// # Safety
    /// Sources must be trusted PIC plugins; instantiate must return the matching instance.
    pub unsafe fn load_wasm_plugins<'env>(
        sources: swc_next_bridge::NativeBytes<'_>,
        layout: String,
        instantiate: loader::node::Instantiate<'env>,
    ) -> napi::Result<loader::node::LoadPromise<'env>> {
        unsafe { loader::PluginRunner::load_wasm_plugins(&sources, &layout, instantiate) }
    }
}
