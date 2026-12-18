//! Internal synchronous JavaScript plugin hook for the v1 transformer pipeline.

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::AstCtx;
use swc_next_ecma_semantic::Semantic;

/// Pass flag indicating that Rust should run semantic analysis and pass the
/// serialized semantic buffer to the JavaScript plugin pass.
pub const PASS_FLAG_SEMANTIC: u8 = 1 << 0;
const ALL_PASS_FLAGS: u8 = PASS_FLAG_SEMANTIC;
const PLAN_HEADER_SIZE: usize = 4;

/// Decoded pass schedule for synchronous JavaScript plugins.
///
/// The JS runner groups consecutive non-semantic plugins in the same stage into
/// one AST transfer pass (running each plugin's walk separately) and isolates
/// each `semantic: true` plugin into its own pass, then encodes the resulting
/// schedule as a flat byte slice:
///
/// - bytes `0..2`: `after_parse_count` (`u16` little-endian)
/// - bytes `2..4`: `before_codegen_count` (`u16` little-endian)
/// - bytes `4..4 + after_parse_count`: per-pass flags for `afterParse`
/// - remaining bytes: per-pass flags for `beforeCodegen`
///
/// Each pass byte is `0x00` (plain AST pass) or [`PASS_FLAG_SEMANTIC`] (`0x01`,
/// analyze the current AST and attach a serialized semantic buffer). Pass
/// callbacks receive a flat 0-based `pass_index` covering `afterParse` followed
/// by `beforeCodegen`.
///
/// # Example
///
/// Given `afterParse` plugins `[p1(false), p2(false), p3(true), p4(false)]` and
/// `beforeCodegen` plugins `[p5(true), p6(false)]`:
///
/// - `afterParse` compiles to 3 passes: `0: [p1, p2]`, `1: [p3]` (semantic), `2: [p4]`.
/// - `beforeCodegen` compiles to 2 passes: `3: [p5]` (semantic), `4: [p6]`.
///
/// ```text
/// [ 0x03, 0x00,   0x02, 0x00,   0x00, 0x01, 0x00,   0x01, 0x00 ]
///   └── 3 ────┘   └── 2 ────┘   └── afterParse ─┘   └ before ─┘
///                               pass 0   1    2      pass 3   4
/// ```
///
/// An empty slice or a header with `0` total passes decodes to `Ok(None)` and
/// takes the zero-transfer Rust fast path.
#[derive(Debug, Clone)]
pub struct PluginPlan {
    after_parse_count: usize,
    passes: Vec<u8>,
}

impl PluginPlan {
    pub fn decode(bytes: &[u8]) -> Result<Option<Self>, String> {
        if bytes.is_empty() {
            return Ok(None);
        }
        if bytes.len() < PLAN_HEADER_SIZE {
            return Err(format!(
                "invalid JavaScript plugin plan: expected at least {PLAN_HEADER_SIZE} bytes, got {}",
                bytes.len()
            ));
        }
        let after_parse_count = u16::from_le_bytes([bytes[0], bytes[1]]) as usize;
        let before_codegen_count = u16::from_le_bytes([bytes[2], bytes[3]]) as usize;
        let total = after_parse_count + before_codegen_count;
        if bytes.len() != PLAN_HEADER_SIZE + total {
            return Err(format!(
                "invalid JavaScript plugin plan length: expected {}, got {}",
                PLAN_HEADER_SIZE + total,
                bytes.len()
            ));
        }
        if total == 0 {
            return Ok(None);
        }
        let passes = &bytes[PLAN_HEADER_SIZE..];
        for (index, &flags) in passes.iter().enumerate() {
            if flags & !ALL_PASS_FLAGS != 0 {
                return Err(format!(
                    "invalid JavaScript plugin pass flags at index {index}: {flags}"
                ));
            }
        }
        Ok(Some(Self {
            after_parse_count,
            passes: passes.to_vec(),
        }))
    }

    #[inline]
    pub fn after_parse(&self) -> &[u8] {
        &self.passes[..self.after_parse_count]
    }

    #[inline]
    pub fn before_codegen(&self) -> &[u8] {
        &self.passes[self.after_parse_count..]
    }

    #[inline]
    pub fn before_codegen_base_index(&self) -> u32 {
        self.after_parse_count as u32
    }
}

pub trait JsPluginRunner {
    type Error;

    fn plan(&self) -> &PluginPlan;

    fn run_pass<'a>(
        &mut self,
        pass_index: u32,
        ast: &AstCtx<'a>,
        semantic: Option<&Semantic<'a>>,
        source: &'a str,
        allocator: &'a Allocator,
    ) -> Result<AstCtx<'a>, Self::Error>;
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
    use swc_next_ecma_semantic::{Semantic, ffi as semantic_ffi};

    use super::{JsPluginRunner, PluginPlan};

    /// Node-API callback for synchronous JavaScript plugin passes.
    pub type JsPluginCallback<'env> =
        Function<'env, FnArgs<(u32, Buffer, Option<Buffer>)>, NativeBytes<'env>>;

    pub struct JsPluginRunnerViaNapi<'env> {
        env: &'env napi::Env,
        plan: PluginPlan,
        source_utf16_len: usize,
        callback: JsPluginCallback<'env>,
    }

    impl<'env> JsPluginRunnerViaNapi<'env> {
        pub fn new(
            env: &'env napi::Env,
            plan: PluginPlan,
            source_utf16_len: usize,
            callback: JsPluginCallback<'env>,
        ) -> Self {
            Self {
                env,
                plan,
                source_utf16_len,
                callback,
            }
        }
    }

    impl JsPluginRunner for JsPluginRunnerViaNapi<'_> {
        type Error = napi::Error;

        #[inline]
        fn plan(&self) -> &PluginPlan {
            &self.plan
        }

        fn run_pass<'a>(
            &mut self,
            pass_index: u32,
            ast: &AstCtx<'a>,
            semantic: Option<&Semantic<'a>>,
            source: &'a str,
            allocator: &'a Allocator,
        ) -> Result<AstCtx<'a>, napi::Error> {
            let size = ast_ffi::buffer_size(ast, &[]);
            let mut buffer = create_buffer(self.env, size)?;
            ast_ffi::serialize_into(ast, &[], buffer.as_mut(), self.source_utf16_len);

            let semantic_buffer = match semantic {
                Some(sem) => {
                    let sem_size = semantic_ffi::buffer_size(sem);
                    let mut sem_buf = create_buffer(self.env, sem_size)?;
                    semantic_ffi::serialize_into(sem, sem_buf.as_mut());
                    Some(sem_buf)
                }
                None => None,
            };

            let edited = self
                .callback
                .call(FnArgs::from((pass_index, buffer, semantic_buffer)))?;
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
    use swc_next_ecma_semantic::{Semantic, ffi as semantic_ffi};

    use super::{JsPluginRunner, PluginPlan};

    #[link(wasm_import_module = "swc_js_plugin")]
    unsafe extern "C" {
        fn invoke_js_plugin(
            pass_index: u32,
            ast_ptr: u32,
            ast_len: u32,
            sem_ptr: u32,
            sem_len: u32,
        ) -> u32;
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
        plan: PluginPlan,
        source_utf16_len: usize,
    }

    impl JsPluginRunnerViaWasmImport {
        pub fn new(plan: PluginPlan, source_utf16_len: usize) -> Self {
            Self {
                plan,
                source_utf16_len,
            }
        }
    }

    impl JsPluginRunner for JsPluginRunnerViaWasmImport {
        type Error = String;

        #[inline]
        fn plan(&self) -> &PluginPlan {
            &self.plan
        }

        fn run_pass<'a>(
            &mut self,
            pass_index: u32,
            ast: &AstCtx<'a>,
            semantic: Option<&Semantic<'a>>,
            source: &'a str,
            allocator: &'a Allocator,
        ) -> Result<AstCtx<'a>, String> {
            let size = ast_ffi::buffer_size(ast, &[]);
            let mut buffer = vec![0u8; size];
            ast_ffi::serialize_into(ast, &[], &mut buffer, self.source_utf16_len);

            let sem_buffer = match semantic {
                Some(sem) => {
                    let sem_size = semantic_ffi::buffer_size(sem);
                    let mut sem_buf = vec![0u8; sem_size];
                    semantic_ffi::serialize_into(sem, &mut sem_buf);
                    sem_buf
                }
                None => Vec::new(),
            };

            let ptr = unsafe {
                invoke_js_plugin(
                    pass_index,
                    buffer.as_ptr() as u32,
                    u32::try_from(buffer.len()).expect("AST buffer exceeds u32"),
                    sem_buffer.as_ptr() as u32,
                    u32::try_from(sem_buffer.len()).expect("semantic buffer exceeds u32"),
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
