#[cfg(all(
    target_arch = "wasm32",
    feature = "wasm_plugin",
    feature = "internal_repr"
))]
compile_error!("build the Wasm plugin guest and AST provider in separate Cargo invocations");

mod assert_api;
mod ast;
mod ast_ctx;
pub mod brand;
mod comment;
mod derive;
mod diagnostic;
mod handle;
mod syntax;
mod visit;

cfg_select! {
    all(target_arch = "wasm32", feature = "wasm_plugin") => {
        mod wasm_plugin;
        pub use wasm_plugin::{
            Ast, Traverse, TraverseMut, TraverseMutWith, TraverseWith, Visit, VisitMut,
            VisitMutWith, VisitWith,
        };

        #[doc(hidden)]
        pub mod __private {
            pub use crate::wasm_plugin::run_wasm_plugin;
        }
    }
    _ => {
        mod native;
        pub use native::ffi;
        #[cfg(feature = "internal_ffi2")]
        #[doc(hidden)]
        pub use native::ffi2;
        pub use native::{
            Ast, Traverse, TraverseMut, TraverseMutWith, TraverseWith, Visit, VisitMut,
            VisitMutWith, VisitWith,
        };

        /// Exports a Wasm AST transform taking `&Allocator` and `&mut AstCtx<'_>`.
        ///
        /// Expands to the Wasm plugin entry points on `wasm32` targets and to
        /// nothing on other targets.
        #[cfg(feature = "wasm_plugin")]
        #[macro_export]
        macro_rules! wasm_plugin {
            ($transform:path) => {};
        }
    }
}

mod generated {
    mod ast_clone_in;
    pub mod ast_node;
}

pub use ast::*;
pub use ast_ctx::AstCtx;
pub use comment::*;
pub use derive::*;
pub use diagnostic::*;
pub use generated::ast_node::*;
pub use handle::{
    AstNode, AstUtf8, AstWtf8, ExtraDataId, NodeId, ReferenceId, ScopeId, SubRange, SymbolId,
};
pub use syntax::*;
pub use visit::{TraverseAction, TraverseCtx, TraverseMutCtx};

pub const DUMMY_SP: Span = Span { start: 0, end: 0 };

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

impl Span {
    pub fn new(start: u32, end: u32) -> Self {
        Self { start, end }
    }

    pub fn is_dummy(self) -> bool {
        self.start == 0 && self.end == 0
    }
}

impl std::fmt::Debug for Span {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}..{}", self.start, self.end)
    }
}
