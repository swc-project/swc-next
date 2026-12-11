mod ast;
mod ast_ctx;
mod derive;
mod syntax;
mod visit;
mod wire;

mod generated {
    mod ast_clone_in;
    pub(super) mod ast_node;
    #[allow(unused, clippy::useless_conversion, clippy::single_match)]
    pub(super) mod ast_visitor {
        swc_next_ecma_ast::define_ast_visitors!(crate);
    }
    mod wasm_ast_variants;
}

mod node_id;

pub use ast::*;
pub use ast_ctx::AstCtx;
pub use derive::*;
pub use generated::{ast_node::*, ast_visitor::*};
pub use node_id::{AstNode, ExtraData, ExtraDataId, ExtraDataUnit, NodeId, SubRange};
use swc_next_ecma_ast::__private;
pub use swc_next_ecma_ast::{
    AstUtf8, AstWtf8, Comment, CommentKind, CommentPosition, DUMMY_SP, Diagnostic, Label,
    ReferenceId, ScopeId, Severity, Span, SymbolId, brand, define_optional_index_type,
};
pub use syntax::*;
pub use visit::{TraverseAction, TraverseCtx, TraverseMutCtx};
