//! The prepared provider is shared. Each JS handle owns a loaded instance;
//! the runner retains it only for the current synchronous call.

use std::{rc::Rc, sync::LazyLock};

use swc_next_ecma_ast::{AstCtx, Diagnostic};
#[cfg(target_family = "wasm")]
pub use swc_next_plugin_backend_js::JsInstance;
#[cfg(not(target_family = "wasm"))]
use swc_next_plugin_backend_napi::NapiInstance;
use swc_next_plugin_runtime::{
    Instance, TrustedInstance,
    compose::{LinkedModule, Prepared},
    instantiation,
};

#[cfg(not(target_family = "wasm"))]
pub use super::js_plugin::node::JsPluginRunnerViaNapi as PluginRunner;
#[cfg(target_family = "wasm")]
pub use super::js_plugin::wasm::JsPluginRunnerViaWasmImport as PluginRunner;

static PROVIDER: LazyLock<Result<Prepared, String>> =
    LazyLock::new(|| Prepared::new().map_err(|e| e.to_string()));

#[cfg(target_family = "wasm")]
type LoadedInstance = Instance<JsInstance>;
#[cfg(not(target_family = "wasm"))]
type LoadedInstance = Instance<NapiInstance>;

unsafe fn relink(mut sources: &[u8]) -> Result<LinkedModule, String> {
    let provider = PROVIDER.as_ref().map_err(Clone::clone)?;
    let mut plugins = Vec::new();
    while !sources.is_empty() {
        let (len, rest) = sources
            .split_first_chunk::<4>()
            .ok_or("missing Wasm plugin length")?;
        let (bytes, tail) = rest
            .split_at_checked(u32::from_le_bytes(*len) as usize)
            .ok_or("invalid Wasm plugin length")?;
        // SAFETY: the loader requires trusted plugins built for this SDK.
        plugins.push(unsafe { provider.compile(bytes) }.map_err(|e| format!("{e:#}"))?);
        sources = tail;
    }
    provider.relink(&plugins).map_err(|e| format!("{e:#}"))
}

pub(super) struct WasmPlugins(Vec<Rc<LoadedInstance>>);

impl WasmPlugins {
    pub(super) fn run_pass(
        &self,
        slot: u32,
        index: u32,
        ast: &mut AstCtx,
        filename: &str,
    ) -> Result<Vec<Diagnostic>, String> {
        let instance = self
            .0
            .get(slot as usize)
            .ok_or("unknown Wasm plugin instance")?;
        instance
            .import_ast(ast, filename)
            .and_then(|mut handle| {
                let diagnostics = instance.transform(index, &mut handle)?;
                instance.export_ast(ast, &handle)?;
                Ok(diagnostics)
            })
            .map_err(|error| {
                if instance.is_usable() {
                    format!("{error:#}")
                } else {
                    format!(
                        "{error:#}. Call loadWasmPlugins() to reload the disabled batch, then retry with the new handles."
                    )
                }
            })
    }
}

#[cfg(target_family = "wasm")]
mod wasm {
    use super::*;

    impl PluginRunner {
        /// # Safety
        /// Every source must be a trusted plugin built against the matching SDK.
        pub unsafe fn relink_wasm_plugins(sources: &[u8]) -> Result<Vec<u8>, String> {
            unsafe { relink(sources) }.map(swc_next_plugin_backend_js::encode_linked_module)
        }

        /// # Safety
        /// The host must supply a fresh instance of the trusted relinked module
        /// with its matching options import and ordered transform exports.
        pub unsafe fn bind_wasm_plugins(instance: JsInstance) -> Result<u32, String> {
            let loaded = instantiation(unsafe { TrustedInstance::new(instance) })
                .map_err(|e| format!("{e:#}"))?;
            Ok(Rc::into_raw(Rc::new(loaded)) as u32)
        }
    }

    impl WasmPlugins {
        /// # Safety
        /// Each word is a live reference returned by this module's loader, copied
        /// from a branded handle by the binding, never from the caller's pass plan.
        pub(in crate::js::transformer::bridge) unsafe fn from_handles(
            words: &[u32],
        ) -> Result<Self, String> {
            let mut instances = Vec::with_capacity(words.len());
            for &word in words {
                let ptr = word as *const LoadedInstance;
                if ptr.is_null() {
                    return Err("invalid Wasm plugin instance".into());
                }
                // SAFETY: borrow the handle's live reference for this transform.
                unsafe { Rc::increment_strong_count(ptr) };
                instances.push(unsafe { Rc::from_raw(ptr) });
            }
            Ok(Self(instances))
        }
    }

    // Private raw ABI. The binding releases its strong reference on failure or finalization.
    #[unsafe(no_mangle)]
    unsafe extern "C" fn __swc_drop_wasm_plugins(ptr: u32) {
        unsafe { drop(Rc::from_raw(ptr as *const LoadedInstance)) };
    }
}

#[cfg(not(target_family = "wasm"))]
pub mod node {
    use super::*;
    use swc_next_bridge::napi::{
        self,
        bindgen_prelude::{External, Object, Uint8Array},
    };

    /// Payload of a binding-local Node-API external, finalized on its owning environment.
    pub struct Instance {
        env: napi::Env,
        loaded: Rc<LoadedInstance>,
    }

    impl WasmPlugins {
        pub(in crate::js::transformer::bridge) fn from_handles(
            env: &napi::Env,
            handles: &[napi::JsExternal<'_>],
        ) -> napi::Result<Self> {
            let mut instances = Vec::with_capacity(handles.len());
            for handle in handles {
                let instance = handle.get_value::<Instance>()?;
                if instance.env.raw() != env.raw() {
                    return Err(napi::Error::from_reason(
                        "Wasm plugin instance belongs to another environment",
                    ));
                }
                instances.push(Rc::clone(&instance.loaded));
            }
            Ok(Self(instances))
        }
    }

    impl PluginRunner<'_> {
        /// # Safety
        /// Every source must be a trusted plugin built against the matching SDK.
        pub unsafe fn relink_wasm_plugins(
            sources: &[u8],
        ) -> napi::Result<(Uint8Array, Vec<String>)> {
            let linked = unsafe { relink(sources) }.map_err(napi::Error::from_reason)?;
            Ok((
                Uint8Array::from(linked.wasm.into_vec()),
                linked.plugin_exports,
            ))
        }

        /// # Safety
        /// The host must supply the freshly instantiated linked module from this environment
        /// and the transform names returned by that relink, in order.
        pub unsafe fn bind_wasm_plugins(
            env: napi::Env,
            instance: Object<'_>,
            plugin_exports: &[String],
        ) -> napi::Result<External<Instance>> {
            let base = unsafe { NapiInstance::from_instance(env, instance, plugin_exports)? };
            let loaded = instantiation(unsafe { TrustedInstance::new(base) })
                .map_err(|e| napi::Error::from_reason(format!("{e:#}")))?;
            Ok(External::new(Instance {
                env,
                loaded: Rc::new(loaded),
            }))
        }
    }
}
