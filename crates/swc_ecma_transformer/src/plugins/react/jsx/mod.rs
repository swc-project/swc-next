//! `cargo run --example jsx`
//!
//! ```jsx
#![doc = include_str!("../../../../examples/jsx/input.jsx")]
//! ```

use self::{self_context::JsxSelfContext, source::SourceLocations};
use super::JsxOptions;
use crate::context::{BoundIdentifier, TransformCtx};
pub(crate) use runtime::RuntimeBindings;
use swc_next_ecma_ast::{Ast, Lang, NodeId, Program, Stmt};

mod build;
mod elements;
mod runtime;
mod self_context;
mod source;
mod text;

#[derive(Clone, Copy)]
struct LoweringContext {
    opening_end: u32,
    automatic_fallback: bool,
    can_add_self: bool,
}

pub(super) struct Jsx<'o> {
    options: &'o JsxOptions,
    pure: bool,
    bindings: RuntimeBindings<'o>,
    self_context: Option<JsxSelfContext>,
    source_locations: SourceLocations,
    source_path: &'o str,
    filename: Option<BoundIdentifier>,
    runtime_import_anchor: Option<Stmt>,
}

impl<'o> Jsx<'o> {
    pub(super) fn new(
        options: &'o JsxOptions,
        bindings: RuntimeBindings<'o>,
        source_path: Option<&'o str>,
        runtime_import_anchor: Option<Stmt>,
    ) -> Self {
        let pure = options
            .pure
            .unwrap_or(options.import_source.is_none() && options.pragma.is_none());
        Self {
            options,
            pure,
            bindings,
            self_context: (options.development && options.source_self).then(JsxSelfContext::new),
            source_locations: SourceLocations::default(),
            source_path: source_path.unwrap_or_default(),
            filename: None,
            runtime_import_anchor,
        }
    }

    pub(super) fn implicit_roots(&self) -> [Option<&'o str>; 2] {
        self.bindings.implicit_roots()
    }

    pub(super) fn enter_node(&mut self, node: NodeId, ast: &Ast<'_>) {
        if let Some(context) = &mut self.self_context {
            context.enter_node(ast.kind_data(node), ast);
        }
    }

    pub(super) fn exit_node(&mut self, node: NodeId) {
        if let Some(context) = &mut self.self_context {
            context.leave_node(node);
        }
    }

    pub(super) fn finish_program(&mut self, program: Program, ctx: &mut TransformCtx<'_, '_>) {
        debug_assert!(
            self.self_context
                .as_ref()
                .is_none_or(JsxSelfContext::is_empty)
        );
        self.insert_program_bindings(program, ctx);
        let lang = match ctx.ast.lang() {
            Lang::Jsx => Lang::Js,
            Lang::Tsx => Lang::Ts,
            lang => lang,
        };
        ctx.ast.set_source_metadata(ctx.ast.source_type(), lang);
        ctx.index_allocations();
    }
}
