//! SDK for building general-purpose SWC Next native and Wasm transform plugins.
//!
//! Plugins implement [`TransformPlugin`] against the full [`swc_next_ecma_ast::Ast`]
//! API and export either:
//! - an in-process zero-copy native plugin via [`export_native_plugin!`], or
//! - a sandboxed Wasm guest plugin via [`export_wasm_plugin!`].

pub mod abi;
#[doc(hidden)]
pub mod runtime;

pub use swc_next_allocator as allocator;
pub use swc_next_ecma_ast as ast;

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Ast, AstCtx, ffi2::BorrowedAst};

/// Pipeline stage at which a transform plugin executes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Stage {
    AfterParse = 1,
    BeforeCodegen = 2,
}

impl Stage {
    pub fn from_raw(value: u32) -> Option<Self> {
        match value {
            1 => Some(Self::AfterParse),
            2 => Some(Self::BeforeCodegen),
            _ => None,
        }
    }
}

enum Storage<'a> {
    /// Direct in-place mutable borrow of the host AST (zero-copy native plugins).
    InPlace(&'a mut AstCtx<'a>),
    /// Zero-copy read-only borrow with copy-on-write arena (sandboxed Wasm plugins).
    CopyOnWrite {
        borrowed: &'a BorrowedAst<'a>,
        allocator: &'a Allocator,
        owned: Option<AstCtx<'a>>,
    },
}

/// Per-file execution context passed to [`TransformPlugin::transform`].
///
/// - On native plugins, both [`Self::ast`] and [`Self::ast_mut`] access the host
///   [`Ast`] directly in place with zero copies.
/// - On Wasm plugins, [`Self::ast`] borrows the incoming AST without copying and
///   [`Self::ast_mut`] copies on write into guest arena storage.
pub struct PluginContext<'a> {
    filename: Option<&'a str>,
    config: &'a str,
    stage: Stage,
    storage: Storage<'a>,
    modified: bool,
    edits: u64,
}

impl<'a> PluginContext<'a> {
    #[doc(hidden)]
    pub fn new_in_place(
        filename: Option<&'a str>,
        config: &'a str,
        stage: Stage,
        ast: &'a mut AstCtx<'a>,
    ) -> Self {
        Self {
            filename,
            config,
            stage,
            storage: Storage::InPlace(ast),
            modified: false,
            edits: 0,
        }
    }

    #[doc(hidden)]
    pub fn new_copy_on_write(
        filename: Option<&'a str>,
        config: &'a str,
        stage: Stage,
        borrowed: &'a BorrowedAst<'a>,
        allocator: &'a Allocator,
    ) -> Self {
        Self {
            filename,
            config,
            stage,
            storage: Storage::CopyOnWrite {
                borrowed,
                allocator,
                owned: None,
            },
            modified: false,
            edits: 0,
        }
    }

    /// Optional filename configured for the transform call.
    #[inline]
    pub fn filename(&self) -> Option<&'a str> {
        self.filename
    }

    /// Opaque UTF-8 configuration string passed for this plugin entry.
    #[inline]
    pub fn config(&self) -> &'a str {
        self.config
    }

    /// Pipeline stage for the current pass.
    #[inline]
    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// Original UTF-8 source text of the file being transformed.
    #[inline]
    pub fn source(&self) -> &'a str {
        match &self.storage {
            Storage::InPlace(ast) => ast.source(),
            Storage::CopyOnWrite { borrowed, .. } => borrowed.source(),
        }
    }

    /// Read-only access to the full AST without copying.
    #[inline]
    pub fn ast(&self) -> &Ast<'a> {
        match &self.storage {
            // SAFETY: `self` exclusively borrows `ast`.
            Storage::InPlace(ast) => unsafe { ast.ast() },
            Storage::CopyOnWrite {
                owned: Some(owned), ..
            } => unsafe { owned.ast() },
            Storage::CopyOnWrite { borrowed, .. } => unsafe { borrowed.ast() },
        }
    }

    /// Mutable access to the full AST.
    ///
    /// Native plugins mutate the host AST directly in place; Wasm plugins lazily
    /// clone into guest arena storage on first call.
    #[inline]
    pub fn ast_mut(&mut self) -> &mut Ast<'a> {
        self.modified = true;
        match &mut self.storage {
            // SAFETY: `self` exclusively borrows `ast`.
            Storage::InPlace(ast) => unsafe { ast.ast_mut() },
            Storage::CopyOnWrite {
                borrowed,
                allocator,
                owned,
            } => {
                let owned = owned.get_or_insert_with(|| {
                    borrowed
                        .to_owned_with_source(borrowed.source(), allocator)
                        .expect("borrowed AST source matches itself")
                });
                // SAFETY: `self` exclusively owns `owned`.
                unsafe { owned.ast_mut() }
            }
        }
    }

    /// Returns whether the plugin has marked the AST as modified.
    #[inline]
    pub fn is_modified(&self) -> bool {
        self.modified
    }

    /// Mark the AST as unchanged when a mutable traversal made no edits.
    #[inline]
    pub fn mark_unchanged(&mut self) {
        self.modified = false;
    }

    /// Record applied edits for optional benchmark instrumentation.
    #[inline]
    pub fn record_edits(&mut self, count: u64) {
        self.edits += count;
    }

    /// Record a single applied edit for optional benchmark instrumentation.
    #[inline]
    pub fn record_edit(&mut self) {
        self.edits += 1;
    }

    #[doc(hidden)]
    pub fn edit_count(&self) -> u64 {
        self.edits
    }

    #[doc(hidden)]
    pub fn into_modified_ast(self) -> Option<AstCtx<'a>> {
        if !self.modified {
            return None;
        }
        match self.storage {
            Storage::InPlace(_) => None,
            Storage::CopyOnWrite { owned, .. } => owned,
        }
    }
}

/// Trait implemented by general-purpose SWC Next transform plugins.
pub trait TransformPlugin {
    fn transform(&self, ctx: &mut PluginContext<'_>) -> Result<(), String>;
}

/// Export a [`TransformPlugin`] as an in-process zero-copy native shared library (`cdylib`).
///
/// Installs a host-forwarding `#[global_allocator]` so arena growth inside
/// in-place AST mutations uses the host's allocator safely.
#[macro_export]
macro_rules! export_native_plugin {
    ($plugin:expr) => {
        #[cfg(all(not(test), not(target_family = "wasm")))]
        #[global_allocator]
        static __SWC_NEXT_HOST_ALLOC: $crate::runtime::HostAllocator =
            $crate::runtime::HostAllocator;

        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn swc_next_plugin_init_v2(
            api: *const $crate::abi::HostApi,
            transform_out: *mut Option<$crate::abi::TransformFn>,
        ) -> i32 {
            unsafe extern "C" fn __swc_next_native_transform(
                api: *const $crate::abi::HostApi,
                context: *mut ::core::ffi::c_void,
            ) -> i32 {
                let plugin = $plugin;
                unsafe { $crate::runtime::run_native(&plugin, api, context) }
            }
            unsafe {
                $crate::runtime::init_native(api, transform_out, __swc_next_native_transform)
            }
        }
    };
}

/// Export a [`TransformPlugin`] as a sandboxed Wasm guest module (`wasm32-unknown-unknown` `cdylib`).
#[macro_export]
macro_rules! export_wasm_plugin {
    ($plugin:expr) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn swc_next_plugin_abi() -> u32 {
            $crate::abi::ABI_VERSION
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn swc_next_plugin_ast_fingerprint() -> u64 {
            $crate::abi::AST_LAYOUT_FINGERPRINT
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn swc_next_plugin_alloc(length: u32) -> *mut u8 {
            $crate::runtime::wasm_alloc(length)
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn swc_next_plugin_transform(
            pointer: *const u8,
            ast_len: u32,
            filename_len: u32,
            config_len: u32,
            stage: u32,
        ) -> u64 {
            let plugin = $plugin;
            unsafe {
                $crate::runtime::run_wasm(
                    &plugin,
                    pointer,
                    ast_len,
                    filename_len,
                    config_len,
                    stage,
                )
            }
        }
    };
}
