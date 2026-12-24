//! Internal synchronous JavaScript and Wasm plugin hooks for the v1 transformer pipeline.

use std::ops::Range;

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{AstCtx, Diagnostic};
use swc_next_ecma_semantic::Semantic;

/// A JS pass transfers its AST to the JS walker. A Wasm pass instead names
/// one transform on a loaded instance supplied to this call and never invokes JS visitors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginPass {
    Js { semantic: bool },
    Wasm { instance: u32, index: u32 },
}

/// Decoded pass schedule for synchronous JavaScript and Wasm plugins.
///
/// Within each stage, consecutive plain JS visitors share an AST transfer, but
/// run their walks separately. A semantic JS visitor starts a new pass with
/// fresh scope and binding information; following plain visitors can share it.
/// A Wasm plugin ends the current JS pass and runs directly on the Rust side.
///
/// The JS runner encodes the schedule as a flat byte slice:
///
/// - Bytes `0..2`: number of `afterParse` passes (`u16`, little-endian).
/// - Bytes `2..4`: number of `beforeCodegen` passes (`u16`, little-endian).
/// - Remaining bytes: entries for `afterParse`, then entries for `beforeCodegen`.
///   `0x00` is a plain JS pass; `0x01` requests a semantic buffer for the JS
///   callback. `0x02` is a Wasm pass followed by its slot in this call's instance
///   array and its transform index (two little-endian `u32`s).
///
/// Callbacks use the flat zero-based pass index, counting Wasm entries even
/// though those entries never call back into a JS visitor. For example:
///
/// ```text
/// 02 00  01 00                 2 afterParse passes, 1 beforeCodegen pass
/// 01                           pass 0: semantic JS visitor, then a plain visitor
/// 02 07 00 00 00 01 00 00 00   pass 1: Wasm instance slot 7, transform 1
/// 00                           pass 2: plain JS visitor before codegen
/// ```
///
/// An empty slice or a header with zero total passes selects the zero-transfer
/// Rust fast path.
#[derive(Debug, Clone)]
pub struct PluginPlan {
    after_parse_count: usize,
    passes: Vec<PluginPass>,
}

impl PluginPlan {
    pub fn decode(bytes: &[u8]) -> Result<Option<Self>, String> {
        use crate::js::bridge::reader::Reader;
        if bytes.is_empty() {
            return Ok(None);
        }
        let mut reader = Reader::new(bytes, 0);
        let invalid = "invalid JavaScript plugin plan";
        let after_parse_count = reader.read_u16().ok_or(invalid)? as usize;
        let before = reader.read_u16().ok_or(invalid)? as usize;
        let count = after_parse_count + before;
        if count > bytes.len() - 4 {
            return Err(invalid.into());
        }
        let mut passes = Vec::with_capacity(count);
        for _ in 0..count {
            passes.push(match reader.read_u8() {
                Some(0) => PluginPass::Js { semantic: false },
                Some(1) => PluginPass::Js { semantic: true },
                Some(2) => PluginPass::Wasm {
                    instance: reader.read_u32().ok_or(invalid)?,
                    index: reader.read_u32().ok_or(invalid)?,
                },
                _ => return Err(invalid.into()),
            });
        }
        if !reader.is_done() {
            return Err(invalid.into());
        }
        Ok((count != 0).then_some(Self {
            after_parse_count,
            passes,
        }))
    }

    pub fn after_parse(&self) -> Range<usize> {
        0..self.after_parse_count
    }

    pub fn before_codegen(&self) -> Range<usize> {
        self.after_parse_count..self.passes.len()
    }

    pub fn pass(&self, index: usize) -> PluginPass {
        self.passes[index]
    }

    #[cfg(not(target_family = "wasm"))]
    fn has_js_passes(&self) -> bool {
        self.passes
            .iter()
            .any(|p| matches!(p, PluginPass::Js { .. }))
    }
}

pub trait JsPluginRunner {
    type Error;

    fn plan(&self) -> &PluginPlan;

    fn run_wasm_pass(
        &mut self,
        instance: u32,
        index: u32,
        ast: &mut AstCtx,
        filename: &str,
    ) -> Result<Vec<Diagnostic>, Self::Error>;

    fn run_js_pass<'a>(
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
    use swc_next_ecma_ast::{AstCtx, Diagnostic, ffi::ast as ast_ffi};
    use swc_next_ecma_semantic::{Semantic, ffi as semantic_ffi};

    use super::{super::wasm_plugins::WasmPlugins, JsPluginRunner, PluginPlan};

    /// Node-API callback for synchronous JavaScript plugin passes.
    pub type JsPluginCallback<'env> =
        Function<'env, FnArgs<(u32, Buffer, Option<Buffer>)>, NativeBytes<'env>>;

    enum NapiPasses<'env> {
        WasmOnly,
        WithJs {
            env: &'env napi::Env,
            source_utf16_len: usize,
            callback: JsPluginCallback<'env>,
        },
    }

    pub struct JsPluginRunnerViaNapi<'env> {
        plan: PluginPlan,
        wasm: WasmPlugins,
        passes: NapiPasses<'env>,
    }

    impl<'env> JsPluginRunnerViaNapi<'env> {
        pub(in super::super) fn new(
            env: &'env napi::Env,
            plan: PluginPlan,
            source_utf16_len: usize,
            callback: JsPluginCallback<'env>,
            wasm: WasmPlugins,
        ) -> Self {
            Self {
                plan,
                wasm,
                passes: NapiPasses::WithJs {
                    env,
                    source_utf16_len,
                    callback,
                },
            }
        }

        pub(in super::super) fn wasm_only(
            plan: PluginPlan,
            wasm: WasmPlugins,
        ) -> napi::Result<Self> {
            if plan.has_js_passes() {
                return Err(napi::Error::new(
                    napi::Status::InvalidArg,
                    "pluginCallback is required for JavaScript plugin passes",
                ));
            }
            Ok(Self {
                plan,
                wasm,
                passes: NapiPasses::WasmOnly,
            })
        }
    }

    impl JsPluginRunner for JsPluginRunnerViaNapi<'_> {
        type Error = napi::Error;

        fn run_wasm_pass(
            &mut self,
            instance: u32,
            index: u32,
            ast: &mut AstCtx,
            filename: &str,
        ) -> napi::Result<Vec<Diagnostic>> {
            self.wasm
                .run_pass(instance, index, ast, filename)
                .map_err(napi::Error::from_reason)
        }

        #[inline]
        fn plan(&self) -> &PluginPlan {
            &self.plan
        }

        fn run_js_pass<'a>(
            &mut self,
            pass_index: u32,
            ast: &AstCtx<'a>,
            semantic: Option<&Semantic<'a>>,
            source: &'a str,
            allocator: &'a Allocator,
        ) -> Result<AstCtx<'a>, napi::Error> {
            let NapiPasses::WithJs {
                env,
                source_utf16_len,
                callback,
            } = &self.passes
            else {
                unreachable!("a Wasm-only plan has no JS passes");
            };
            let size = ast_ffi::buffer_size(ast, &[]);
            let mut buffer = create_buffer(env, size)?;
            ast_ffi::serialize_into(ast, &[], buffer.as_mut(), *source_utf16_len);

            let semantic_buffer = match semantic {
                Some(sem) => {
                    let sem_size = semantic_ffi::buffer_size(sem);
                    let mut sem_buf = create_buffer(env, sem_size)?;
                    semantic_ffi::serialize_into(sem, sem_buf.as_mut());
                    Some(sem_buf)
                }
                None => None,
            };

            let edited = callback.call(FnArgs::from((pass_index, buffer, semantic_buffer)))?;
            // SAFETY: The JS plugin runner encodes a matching AST transfer buffer
            // against the same `source` and `source_utf16_len`.
            unsafe {
                ast_ffi::deserialize_owned_with_source(
                    &edited,
                    source,
                    *source_utf16_len,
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
    use swc_next_ecma_ast::{AstCtx, Diagnostic, ffi::ast as ast_ffi};
    use swc_next_ecma_semantic::{Semantic, ffi as semantic_ffi};

    use super::{super::wasm_plugins::WasmPlugins, JsPluginRunner, PluginPlan};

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
        wasm: WasmPlugins,
        source_utf16_len: usize,
    }

    impl JsPluginRunnerViaWasmImport {
        pub(in super::super) fn new(
            plan: PluginPlan,
            source_utf16_len: usize,
            wasm: WasmPlugins,
        ) -> Self {
            Self {
                plan,
                wasm,
                source_utf16_len,
            }
        }
    }

    impl JsPluginRunner for JsPluginRunnerViaWasmImport {
        type Error = String;

        fn run_wasm_pass(
            &mut self,
            instance: u32,
            index: u32,
            ast: &mut AstCtx,
            filename: &str,
        ) -> Result<Vec<Diagnostic>, String> {
            self.wasm.run_pass(instance, index, ast, filename)
        }

        #[inline]
        fn plan(&self) -> &PluginPlan {
            &self.plan
        }

        fn run_js_pass<'a>(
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
