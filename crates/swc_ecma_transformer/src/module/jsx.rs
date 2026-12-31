//! Module conversion can run while JSX is preserved for another compiler.
//! Only tag roots are references. A tag like <ui.Panel.Body> keeps both
//! property names and reads its imported root when the element evaluates.
use swc_next_ecma_ast::{
    DUMMY_SP, Diagnostic, GetSpan, JsxIdentifier, JsxMemberExpression, JsxMemberExpressionObject,
    Stmt, is_identifier,
};

use super::record::{Module, Value};
use crate::context::TransformCtx;

impl Module<'_> {
    pub(super) fn jsx_member(
        &self,
        id: JsxIdentifier,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Option<JsxMemberExpression> {
        let symbol = ctx.reference_symbol(id.node_id())?;
        let Some(import) = self.imports.get(&symbol) else {
            if let Some(&name) = self.renamed.get(&symbol) {
                id.set_name(ctx.ast, name);
            }
            return None;
        };
        let binding = self.requests[import.request].binding;
        let Some(property) = import.property else {
            id.set_name(ctx.ast, binding);
            return None;
        };
        let Some(text) = ctx
            .ast
            .get_wtf8(property)
            .as_str()
            .filter(|s| is_identifier(s.as_bytes()))
        else {
            ctx.report(Diagnostic::error(
                "This import needs a computed property. Lower JSX before converting modules.",
                id.span(ctx.ast),
            ));
            return None;
        };
        let span = id.span(ctx.ast);
        let name = ctx.ast.add_utf8(text);
        let object = ctx.ast.jsx_identifier(DUMMY_SP, binding);
        let key = ctx.ast.jsx_identifier(span, name);
        let base = JsxMemberExpressionObject::JsxIdentifier(object);
        Some(ctx.ast.jsx_member_expression(span, base, key))
    }

    /// Preserved JSX has no expression node for its implicit factory calls.
    /// Expose these imports under the exact names a later compiler will use.
    pub(super) fn bind_factories(&self, body: &mut Vec<Stmt>, ctx: &mut TransformCtx<'_, '_>) {
        for &(name, import) in &self.factories {
            let value = self.read(Value::Import(import), ctx);
            body.push(ctx.constant(name, value));
        }
    }
}
