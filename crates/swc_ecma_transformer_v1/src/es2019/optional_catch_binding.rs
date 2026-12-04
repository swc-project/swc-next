use crate::common::TraverseCtx;
use swc_next_ecma_ast::*;

/// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transformer/src/es2019/optional_catch_binding.rs#L22>.
#[inline]
pub(crate) fn enter_catch_clause(
    clause: CatchClause,
    ctx: &mut TraverseMutCtx<'_, '_, TraverseCtx<'_>>,
) {
    if clause.param(ctx.ast).is_none() {
        let binding = ctx.state.resolver.private_binding(ctx.ast, "unused");
        clause.set_param(ctx.ast, Some(BindingPattern::BindingIdentifier(binding)));
    }
}
