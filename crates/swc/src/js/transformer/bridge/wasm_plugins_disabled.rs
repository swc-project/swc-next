use swc_next_ecma_ast::{AstCtx, Diagnostic};

pub(super) struct WasmPlugins;

impl WasmPlugins {
    #[cfg(target_family = "wasm")]
    pub(super) unsafe fn from_handles(_: &[u32]) -> Result<Self, String> {
        Ok(Self)
    }

    #[cfg(not(target_family = "wasm"))]
    pub(super) fn from_handles(
        _: &super::napi::Env,
        _: &[super::napi::JsExternal<'_>],
    ) -> super::napi::Result<Self> {
        Ok(Self)
    }

    pub(super) fn run_pass(
        &self,
        _: u32,
        _: u32,
        _: &mut AstCtx,
        _: &str,
    ) -> Result<Vec<Diagnostic>, String> {
        Err("Wasm plugins are not enabled".into())
    }
}
