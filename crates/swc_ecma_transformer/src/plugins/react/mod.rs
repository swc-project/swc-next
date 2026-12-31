//! JSX, development metadata and Refresh share the same runtime configuration.
use crate::{TransformInput, TransformerOptions, context::TransformCtx};
use swc_next_ecma_ast::{CallExpression, Expr, NodeId, Program};
mod dependencies;
mod display_name;
mod jsx;
mod options;
mod pragma;
mod pure;
mod refresh;

use dependencies::JsxDependencies;
use jsx::RuntimeBindings;
pub use options::{JsxOptions, JsxRuntime, ReactRefreshOptions};
use pragma::Pragmas;

#[cfg(feature = "checks")]
pub(crate) fn checks(checks: &mut crate::checks::Checks<'_>) {
    use swc_next_ecma_ast::NodeKind;

    if checks.options.jsx.as_ref().is_some_and(|jsx| !jsx.preserve) {
        checks.absent("JSX", &[NodeKind::JsxElement, NodeKind::JsxFragment]);
    }
}

pub(crate) struct React<'o> {
    jsx: Option<jsx::Jsx<'o>>,
    filename: Option<&'o str>,
    display_name: bool,
    pure: pure::PureCalls,
}

impl<'o> React<'o> {
    pub(crate) fn prepare<'a: 'o>(
        options: &'o TransformerOptions,
        input: &mut TransformInput<'_, 'a>,
    ) -> (Option<Self>, JsxDependencies<'o>) {
        if options.jsx.is_none() && input.semantic.jsx_usages().is_empty() {
            return (None, JsxDependencies::default());
        }
        let pragmas = Pragmas::resolve(options, input);
        let development = options.jsx.as_ref().is_some_and(|jsx| jsx.development);
        let bindings = RuntimeBindings::new(&pragmas, development);
        let dependencies = JsxDependencies {
            roots: bindings.implicit_roots(),
            imports: Vec::new(),
            header_end: if options.jsx.as_ref().is_none_or(|jsx| jsx.preserve) {
                pragmas.end
            } else {
                0
            },
        };
        let Some(settings) = &options.jsx else {
            return (None, dependencies);
        };
        let filename = options.filename.as_deref();
        let anchor = settings
            .refresh
            .as_ref()
            .and_then(|refresh| input.refresh(refresh, &bindings));
        let pure = if settings.pure.unwrap_or(!settings.preserve) && input.ctx.is_module() {
            // SAFETY: The semantic model describes the current input.
            let ast = unsafe { input.ctx.ast() };
            pure::PureCalls::collect(input.ctx.root_program(), ast, &input.semantic)
        } else {
            pure::PureCalls::default()
        };
        let jsx = (!settings.preserve).then(|| {
            let annotate = settings
                .pure
                .unwrap_or(pragmas.source.is_none() && pragmas.factory.is_none());
            jsx::Jsx::new(settings, bindings, annotate, filename, anchor)
        });
        let react = Self {
            pure,
            jsx,
            filename,
            display_name: settings.display_name,
        };
        (Some(react), dependencies)
    }

    pub(crate) fn enter_node(&mut self, node: NodeId, ast: &swc_next_ecma_ast::Ast<'_>) {
        if let Some(jsx) = &mut self.jsx {
            jsx.enter_node(node, ast);
        }
    }

    pub(crate) fn exit_node(&mut self, node: NodeId) {
        if let Some(jsx) = &mut self.jsx {
            jsx.exit_node(node);
        }
    }

    pub(crate) fn enter_expr(
        &mut self,
        node: Expr,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Option<Expr> {
        self.jsx.as_mut()?.lower_expression(node, ctx)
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
        if let Some(jsx) = &mut self.jsx {
            jsx.finish_program(program, ctx);
        }
    }
}
