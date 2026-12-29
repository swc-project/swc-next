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
    wasm_instances: &[u32],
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
    #[cfg(target_family = "wasm")]
    use loader::JsInstance;
    use swc_next::js::transformer::bridge::wasm_plugins as loader;

    #[cfg(target_family = "wasm")]
    #[bridge]
    /// # Safety
    /// Every source must be a trusted Wasm plugin built against the matching SDK.
    pub unsafe fn relink_wasm_plugins(sources: &[u8]) -> Result<Vec<u8>, String> {
        unsafe { loader::PluginRunner::relink_wasm_plugins(sources) }
    }

    #[cfg(not(target_family = "wasm"))]
    #[napi(
        ts_args_type = "sources: Uint8Array",
        ts_return_type = "[Uint8Array, string[]]"
    )]
    /// # Safety
    /// Every source must be a trusted Wasm plugin built against the matching SDK.
    pub unsafe fn relink_wasm_plugins(
        sources: swc_next_bridge::NativeBytes<'_>,
    ) -> napi::Result<(napi::bindgen_prelude::Uint8Array, Vec<String>)> {
        unsafe { loader::PluginRunner::relink_wasm_plugins(&sources) }
    }

    #[cfg(target_family = "wasm")]
    #[bridge]
    /// # Safety
    /// The host must supply the fresh trusted instance with its matching options and exports.
    pub unsafe fn bind_wasm_plugins(instance: JsInstance) -> Result<u32, String> {
        unsafe { loader::PluginRunner::bind_wasm_plugins(instance) }
    }

    #[cfg(not(target_family = "wasm"))]
    #[napi(
        ts_args_type = "instance: { readonly exports: object }, pluginExports: string[]",
        ts_return_type = "object"
    )]
    /// # Safety
    /// The host must supply the instance and transform names of the matching relink.
    pub unsafe fn bind_wasm_plugins(
        env: napi::Env,
        instance: napi::bindgen_prelude::Object<'_>,
        plugin_exports: Vec<String>,
    ) -> napi::Result<napi::bindgen_prelude::External<loader::node::Instance>> {
        unsafe { loader::PluginRunner::bind_wasm_plugins(env, instance, &plugin_exports) }
    }
}
