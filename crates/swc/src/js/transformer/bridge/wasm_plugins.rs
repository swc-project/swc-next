//! The prepared provider is shared. Each JS handle owns a loaded instance;
//! the runner retains it only for the current synchronous call.

use std::{rc::Rc, sync::LazyLock};

use swc_next_ecma_ast::{AstCtx, Diagnostic};
#[cfg(target_family = "wasm")]
use swc_next_plugin_backend_js::JsInstance as BackendInstance;
#[cfg(not(target_family = "wasm"))]
use swc_next_plugin_backend_napi::NapiInstance as BackendInstance;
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

type LoadedInstance = Instance<BackendInstance>;

unsafe fn prepare(mut sources: &[u8], layout: &str) -> Result<(LinkedModule, Vec<String>), String> {
    let provider = PROVIDER.as_ref().map_err(Clone::clone)?;
    let layout: Vec<(usize, String)> = serde_json::from_str(layout).map_err(|e| e.to_string())?;
    let mut plugins = Vec::with_capacity(layout.len());
    let mut options = Vec::with_capacity(layout.len());
    for (len, config) in layout {
        let (bytes, tail) = sources
            .split_at_checked(len)
            .ok_or("invalid Wasm plugin length")?;
        // SAFETY: the loader requires trusted plugins built for this SDK.
        plugins.push(unsafe { provider.compile(bytes) }.map_err(|e| format!("{e:#}"))?);
        options.push(config);
        sources = tail;
    }
    if !sources.is_empty() {
        return Err("trailing Wasm plugin bytes".into());
    }
    let linked = provider.relink(&plugins).map_err(|e| format!("{e:#}"))?;
    Ok((linked, options))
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
        let handle = instance
            .import_ast(ast, filename)
            .map_err(|e| format!("{e:#}"))?;
        let diagnostics = instance
            .transform(index, &handle)
            .map_err(|e| format!("{e:#}"))?;
        instance
            .export_ast(ast, &handle)
            .map_err(|e| format!("{e:#}"))?;
        Ok(diagnostics)
    }
}

#[cfg(target_family = "wasm")]
mod wasm {
    use super::*;

    impl PluginRunner {
        /// # Safety
        /// Every source must be a trusted plugin built against the matching SDK.
        /// The binding must instantiate the supplied bytes with the matching
        /// options import and transfer the returned strong reference to one JS handle.
        pub unsafe fn load_wasm_plugins(sources: &[u8], layout: &str) -> Result<u32, String> {
            let (linked, options) = unsafe { prepare(sources, layout)? };
            let context = serde_json::to_string(&options).map_err(|e| e.to_string())?;
            let instance =
                BackendInstance::instantiate(&linked, &context).map_err(|e| format!("{e:#}"))?;
            // SAFETY: the host instantiates our linked bytes and supplies the options import.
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
            bytes: &[u8],
        ) -> Result<Self, String> {
            let (words, tail) = bytes.as_chunks::<4>();
            if !tail.is_empty() {
                return Err("invalid Wasm instance table".into());
            }
            let mut instances = Vec::with_capacity(words.len());
            for word in words {
                let ptr = u32::from_le_bytes(*word) as *const LoadedInstance;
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

    // Private raw ABI. Only the binding's finalizer consumes the handle's reference.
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
        bindgen_prelude::{External, FnArgs, Function, Object, PromiseRaw, Uint8Array},
    };

    pub type Instantiate<'env> =
        Function<'env, FnArgs<(Uint8Array, Vec<String>)>, PromiseRaw<'env, Object<'env>>>;

    pub type LoadPromise<'env> = PromiseRaw<'env, External<Instance>>;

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
        /// The sources must be trusted plugins for this SDK. The callback must
        /// return the fresh instance of the supplied module in its own environment.
        pub unsafe fn load_wasm_plugins<'env>(
            sources: &[u8],
            layout: &str,
            instantiate: Instantiate<'env>,
        ) -> napi::Result<LoadPromise<'env>> {
            let (linked, options) =
                unsafe { prepare(sources, layout) }.map_err(napi::Error::from_reason)?;
            let promise = instantiate.call(FnArgs::from((
                Uint8Array::from(linked.wasm.into_vec()),
                options,
            )))?;
            promise.then(move |ctx| {
                // SAFETY: the callback supplies our linked instance. The external
                // owns its handles until GC or teardown of this environment.
                let base = unsafe {
                    TrustedInstance::new(BackendInstance::from_instance(
                        ctx.env,
                        ctx.value,
                        &linked.plugin_exports,
                    )?)
                };
                let loaded =
                    instantiation(base).map_err(|e| napi::Error::from_reason(format!("{e:#}")))?;
                Ok(External::new(Instance {
                    env: ctx.env,
                    loaded: Rc::new(loaded),
                }))
            })
        }
    }
}
