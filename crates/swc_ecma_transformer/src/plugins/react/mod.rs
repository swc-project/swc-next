//! JSX, development metadata and Refresh share the same runtime configuration.
use crate::{TransformInput, TransformerOptions, context::TransformCtx};
use swc_next_ecma_ast::{CallExpression, Expr, NodeId, Program};
mod display_name;
mod jsx;
mod options;
pub(crate) mod pragma;
mod pure;
mod refresh;

use jsx::RuntimeBindings;
pub use options::{JsxOptions, JsxRuntime, ReactRefreshOptions};
use pragma::{PragmaKind, pragmas};

pub(crate) struct React<'o> {
    jsx: jsx::Jsx<'o>,
    filename: Option<&'o str>,
    display_name: bool,
    pure: pure::PureCalls,
}

impl<'o> React<'o> {
    pub(crate) fn new(
        options: &'o TransformerOptions,
        input: &mut TransformInput<'_, '_>,
    ) -> Option<Self> {
        let settings = options.jsx.as_ref()?;
        let filename = options.filename.as_deref();
        let bindings = RuntimeBindings::new(settings, input.ctx.source_type());
        let anchor = settings
            .refresh
            .as_ref()
            .and_then(|refresh| input.refresh(refresh, &bindings));
        let pure = if settings.pure.unwrap_or(true) && input.ctx.is_module() {
            // SAFETY: The semantic model describes the current input.
            let ast = unsafe { input.ctx.ast() };
            pure::PureCalls::collect(input.ctx.root_program(), ast, &input.semantic)
        } else {
            pure::PureCalls::default()
        };
        Some(Self {
            pure,
            jsx: jsx::Jsx::new(settings, bindings, filename, anchor),
            filename,
            display_name: settings.display_name,
        })
    }

    pub(crate) fn implicit_roots(&self) -> [Option<&'o str>; 2] {
        self.jsx.implicit_roots()
    }

    pub(crate) fn enter_node(&mut self, node: NodeId, ast: &swc_next_ecma_ast::Ast<'_>) {
        self.jsx.enter_node(node, ast);
    }

    pub(crate) fn exit_node(&mut self, node: NodeId) {
        self.jsx.exit_node(node);
    }

    pub(crate) fn enter_expr(
        &mut self,
        node: Expr,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Option<Expr> {
        self.jsx.lower_expression(node, ctx)
    }

    pub(crate) fn exit_call_expression(
        &self,
        call: CallExpression,
        ctx: &mut TransformCtx<'_, '_>,
    ) {
        self.pure.annotate(call, ctx);
        if self.display_name {
            display_name::add(call, self.filename, ctx);
        }
    }

    pub(crate) fn exit_program(&mut self, program: Program, ctx: &mut TransformCtx<'_, '_>) {
        self.jsx.finish_program(program, ctx);
    }
}

impl TransformInput<'_, '_> {
    /// Apply JSX pragma comments to the options for this program.
    pub(crate) fn jsx_pragmas(&mut self, options: &mut JsxOptions) {
        let program = self.ctx.root_program();
        // SAFETY: Pragma inspection only reads handles obtained from this AST.
        let ast = unsafe { self.ctx.ast() };
        for (kind, value) in pragmas(program, ast) {
            match kind {
                PragmaKind::Jsx => options.pragma = Some(value.to_owned()),
                PragmaKind::Runtime => match value {
                    "classic" => options.runtime = JsxRuntime::Classic,
                    "automatic" => options.runtime = JsxRuntime::Automatic,
                    _ => {}
                },
                PragmaKind::ImportSource => options.import_source = Some(value.to_owned()),
                PragmaKind::Fragment => options.pragma_frag = Some(value.to_owned()),
            }
        }
    }
}
