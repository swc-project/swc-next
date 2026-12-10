//! Internal synchronous JavaScript plugin hook for the v1 transformer pipeline.

use swc_next_allocator::Allocator;
#[cfg(not(target_family = "wasm"))]
use swc_next_bridge::napi;
use swc_next_ecma_ast::{
    AstCtx,
    ffi::ast::{buffer_size, deserialize_owned_with_source, serialize_into},
};

pub const STAGE_AFTER_PARSE: u32 = 1;
pub const STAGE_BEFORE_CODEGEN: u32 = 2;
const ALL_STAGES: u32 = STAGE_AFTER_PARSE | STAGE_BEFORE_CODEGEN;

pub enum JsPluginError {
    UnsupportedComments,
    Invalid(String),
    #[cfg(not(target_family = "wasm"))]
    Napi(napi::Error),
    #[cfg(target_family = "wasm")]
    JsThrown,
}

impl JsPluginError {
    pub fn message(&self) -> &str {
        match self {
            Self::UnsupportedComments => {
                "Comment preservation across JavaScript plugins is unsupported"
            }
            Self::Invalid(message) => message,
            #[cfg(not(target_family = "wasm"))]
            Self::Napi(error) => &error.reason,
            #[cfg(target_family = "wasm")]
            Self::JsThrown => "JavaScript plugin threw an error",
        }
    }
}

pub fn validate_stages(stages: u32) -> Result<(), JsPluginError> {
    if stages & !ALL_STAGES != 0 {
        return Err(JsPluginError::Invalid(format!(
            "invalid JavaScript plugin stage mask: {stages}"
        )));
    }
    Ok(())
}

pub trait JsPluginRunner {
    fn stages(&self) -> u32;

    fn run_stage<'a>(
        &mut self,
        stage: u32,
        ast: &AstCtx<'a>,
        source: &'a str,
        allocator: &'a Allocator,
    ) -> Result<AstCtx<'a>, JsPluginError>;

    #[inline]
    fn has_stage(&self, stage: u32) -> bool {
        (self.stages() & stage) != 0
    }
}

#[cfg(not(target_family = "wasm"))]
pub struct NativeJsPluginRunner<'env> {
    env: &'env napi::Env,
    stages: u32,
    source_utf16_len: usize,
    callback: napi::bindgen_prelude::Function<
        'env,
        napi::bindgen_prelude::FnArgs<(u32, napi::bindgen_prelude::Buffer)>,
        swc_next_bridge::NativeBytes<'env>,
    >,
}

#[cfg(not(target_family = "wasm"))]
impl<'env> NativeJsPluginRunner<'env> {
    pub fn new(
        env: &'env napi::Env,
        stages: u32,
        source_utf16_len: usize,
        callback: napi::bindgen_prelude::Function<
            'env,
            napi::bindgen_prelude::FnArgs<(u32, napi::bindgen_prelude::Buffer)>,
            swc_next_bridge::NativeBytes<'env>,
        >,
    ) -> Self {
        Self {
            env,
            stages,
            source_utf16_len,
            callback,
        }
    }
}

#[cfg(not(target_family = "wasm"))]
impl JsPluginRunner for NativeJsPluginRunner<'_> {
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
    ) -> Result<AstCtx<'a>, JsPluginError> {
        let size = buffer_size(ast, &[]);
        let mut buffer =
            swc_next_bridge::create_buffer(self.env, size).map_err(JsPluginError::Napi)?;
        serialize_into(ast, &[], buffer.as_mut(), self.source_utf16_len);
        let edited = self
            .callback
            .call(napi::bindgen_prelude::FnArgs::from((stage, buffer)))
            .map_err(JsPluginError::Napi)?;
        // SAFETY: The JS plugin runner encodes a matching AST transfer buffer
        // against the same `source` and `source_utf16_len`.
        unsafe { deserialize_owned_with_source(&edited, source, self.source_utf16_len, allocator) }
            .map_err(|error| JsPluginError::Invalid(error.to_string()))
    }
}

#[cfg(target_family = "wasm")]
#[link(wasm_import_module = "swc_js_plugin")]
unsafe extern "C" {
    fn invoke_js_plugin(stage: u32, ast_ptr: u32, ast_len: u32) -> u32;
}

#[cfg(target_family = "wasm")]
struct WasmAllocationGuard(u32);

#[cfg(target_family = "wasm")]
impl Drop for WasmAllocationGuard {
    fn drop(&mut self) {
        if self.0 != 0 {
            // SAFETY: `self.0` was allocated by `__swc_alloc` on the host side.
            unsafe { swc_next_bridge::wasm::free(self.0) };
        }
    }
}

#[cfg(target_family = "wasm")]
pub struct WasmJsPluginRunner {
    stages: u32,
    source_utf16_len: usize,
}

#[cfg(target_family = "wasm")]
impl WasmJsPluginRunner {
    pub fn new(stages: u32, source_utf16_len: usize) -> Self {
        Self {
            stages,
            source_utf16_len,
        }
    }
}

#[cfg(target_family = "wasm")]
impl JsPluginRunner for WasmJsPluginRunner {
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
    ) -> Result<AstCtx<'a>, JsPluginError> {
        let size = buffer_size(ast, &[]);
        let mut buffer = vec![0u8; size];
        serialize_into(ast, &[], &mut buffer, self.source_utf16_len);
        let ptr = unsafe {
            invoke_js_plugin(
                stage,
                buffer.as_ptr() as u32,
                u32::try_from(buffer.len()).expect("AST buffer exceeds u32"),
            )
        };
        if ptr == 0 {
            return Err(JsPluginError::JsThrown);
        }
        let _guard = WasmAllocationGuard(ptr);
        // SAFETY: The host allocated `[len: u32][payload]` via `__swc_alloc`.
        let edited = unsafe {
            let len = *(ptr as *const u32) as usize;
            std::slice::from_raw_parts((ptr as *const u8).add(4), len)
        };
        // SAFETY: The JS plugin runner encodes a matching AST transfer buffer
        // against the same `source` and `source_utf16_len`.
        unsafe { deserialize_owned_with_source(edited, source, self.source_utf16_len, allocator) }
            .map_err(|error| JsPluginError::Invalid(error.to_string()))
    }
}
