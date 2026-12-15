#[cfg(all(
    target_arch = "wasm32",
    feature = "wasm_plugin",
    feature = "internal_repr"
))]
compile_error!("build the Wasm plugin guest and AST provider in separate Cargo invocations");

mod assert_layout;
mod ast;
mod ast_ctx;
pub mod brand;
mod comment;
mod derive;
mod diagnostic;
mod node_id;
mod semantic;
mod strings;
mod syntax;
mod visit;
#[cfg(feature = "wasm_plugin")]
mod wasm_plugin;

cfg_select! {
    all(target_arch = "wasm32", feature = "wasm_plugin") => {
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
pub use node_id::{AstNode, ExtraDataId, NodeId, SubRange};
pub use semantic::{ReferenceId, ScopeId, SymbolId};
pub use strings::{AstUtf8, AstWtf8};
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

impl<B> From<FormalParameterPattern<B>> for BindingPattern<B> {
    fn from(pattern: FormalParameterPattern<B>) -> Self {
        // SAFETY: all formal parameter binding variants are also BindingPattern variants.
        unsafe { Self::from_node_id_unchecked(pattern.node_id()) }
    }
}
