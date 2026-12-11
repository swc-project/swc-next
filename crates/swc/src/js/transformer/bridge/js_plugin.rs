//! Internal synchronous JavaScript plugin hook for the v1 transformer pipeline.

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::AstCtx;

pub const STAGE_AFTER_PARSE: u32 = 1;
pub const STAGE_BEFORE_CODEGEN: u32 = 2;
const ALL_STAGES: u32 = STAGE_AFTER_PARSE | STAGE_BEFORE_CODEGEN;

pub fn validate_stages(stages: u32) -> Result<(), String> {
    if stages & !ALL_STAGES != 0 {
        return Err(format!("invalid JavaScript plugin stage mask: {stages}"));
    }
    Ok(())
}

pub trait JsPluginRunner {
    type Error;

    fn stages(&self) -> u32;

    fn run_stage<'a>(
        &mut self,
        stage: u32,
        ast: &AstCtx<'a>,
        source: &'a str,
        allocator: &'a Allocator,
    ) -> Result<AstCtx<'a>, Self::Error>;

    #[inline]
    fn has_stage(&self, stage: u32) -> bool {
        (self.stages() & stage) != 0
    }
}

#[cfg(not(target_family = "wasm"))]
pub mod node {
    use swc_next_allocator::Allocator;
    use swc_next_bridge::{
        NativeBytes, create_buffer,
        napi::{
            self,
            bindgen_prelude::{Buffer, FnArgs, Function},
        },
    };
    use swc_next_ecma_ast::{AstCtx, ffi::ast as ast_ffi};

    use super::JsPluginRunner;

    /// Node-API callback for synchronous JavaScript plugin stages.
    pub type JsPluginCallback<'env> = Function<'env, FnArgs<(u32, Buffer)>, NativeBytes<'env>>;

    pub struct JsPluginRunnerViaNapi<'env> {
        env: &'env napi::Env,
        stages: u32,
        source_utf16_len: usize,
        callback: JsPluginCallback<'env>,
    }

    impl<'env> JsPluginRunnerViaNapi<'env> {
        pub fn new(
            env: &'env napi::Env,
            stages: u32,
            source_utf16_len: usize,
            callback: JsPluginCallback<'env>,
        ) -> Self {
            Self {
                env,
                stages,
                source_utf16_len,
                callback,
            }
        }
    }

    impl JsPluginRunner for JsPluginRunnerViaNapi<'_> {
        type Error = napi::Error;

        #[inline]
        fn stages(&self) -> u32 {
            self.stages
        }

        fn run_stage<'a>(
            &mut self,
            stage: u32,
            ast: &AstCtx<'a>,
            source: &'a str,
            allocator: &'a Allocator,
        ) -> Result<AstCtx<'a>, napi::Error> {
            let size = ast_ffi::buffer_size(ast, &[]);
            let mut buffer = create_buffer(self.env, size)?;
            ast_ffi::serialize_into(ast, &[], buffer.as_mut(), self.source_utf16_len);
            let edited = self.callback.call(FnArgs::from((stage, buffer)))?;
            // SAFETY: The JS plugin runner encodes a matching AST transfer buffer
            // against the same `source` and `source_utf16_len`.
            unsafe {
                ast_ffi::deserialize_owned_with_source(
                    &edited,
                    source,
                    self.source_utf16_len,
                    allocator,
                )
            }
            .map_err(|error| napi::Error::new(napi::Status::InvalidArg, error.to_string()))
        }
    }
}

#[cfg(target_family = "wasm")]
pub mod wasm {
    use swc_next_allocator::Allocator;
    use swc_next_ecma_ast::{AstCtx, ffi::ast as ast_ffi};

    use super::JsPluginRunner;

    #[link(wasm_import_module = "swc_js_plugin")]
    unsafe extern "C" {
        fn invoke_js_plugin(stage: u32, ast_ptr: u32, ast_len: u32) -> u32;
    }

    struct WasmAllocationGuard(u32);

    impl Drop for WasmAllocationGuard {
        fn drop(&mut self) {
            if self.0 != 0 {
                // SAFETY: `self.0` was allocated by `__swc_alloc` on the host side.
                unsafe { swc_next_bridge::wasm::free(self.0) };
            }
        }
    }

    pub struct JsPluginRunnerViaWasmImport {
        stages: u32,
        source_utf16_len: usize,
    }

    impl JsPluginRunnerViaWasmImport {
        pub fn new(stages: u32, source_utf16_len: usize) -> Self {
            Self {
                stages,
                source_utf16_len,
            }
        }
    }

    impl JsPluginRunner for JsPluginRunnerViaWasmImport {
        type Error = String;

        #[inline]
        fn stages(&self) -> u32 {
            self.stages
        }

        fn run_stage<'a>(
            &mut self,
            stage: u32,
            ast: &AstCtx<'a>,
            source: &'a str,
            allocator: &'a Allocator,
        ) -> Result<AstCtx<'a>, String> {
            let size = ast_ffi::buffer_size(ast, &[]);
            let mut buffer = vec![0u8; size];
            ast_ffi::serialize_into(ast, &[], &mut buffer, self.source_utf16_len);
            let ptr = unsafe {
                invoke_js_plugin(
                    stage,
                    buffer.as_ptr() as u32,
                    u32::try_from(buffer.len()).expect("AST buffer exceeds u32"),
                )
            };
            if ptr == 0 {
                return Err("JavaScript plugin threw an error".to_owned());
            }
            let _guard = WasmAllocationGuard(ptr);
            // SAFETY: The host allocated `[len: u32][payload]` via `__swc_alloc`.
            let edited = unsafe {
                let len = *(ptr as *const u32) as usize;
                std::slice::from_raw_parts((ptr as *const u8).add(4), len)
            };
            // SAFETY: The JS plugin runner encodes a matching AST transfer buffer
            // against the same `source` and `source_utf16_len`.
            unsafe {
                ast_ffi::deserialize_owned_with_source(
                    edited,
                    source,
                    self.source_utf16_len,
                    allocator,
                )
            }
            .map_err(|error| error.to_string())
        }
    }
}
