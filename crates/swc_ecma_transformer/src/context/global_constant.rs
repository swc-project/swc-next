use swc_next_ecma_ast::IdentifierReference;
use swc_next_ecma_semantic::scope::ScopeFlags;

use super::TransformCtx;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum GlobalConstant {
    Undefined,
    NaN,
    Infinity,
}

impl TransformCtx<'_, '_> {
    /// Query a read only when its value can simplify an active rewrite.
    pub(crate) fn global_constant(&self, id: IdentifierReference) -> Option<GlobalConstant> {
        let value = match self.ast.get_utf8(id.name(self.ast)) {
            "undefined" => GlobalConstant::Undefined,
            "NaN" => GlobalConstant::NaN,
            "Infinity" => GlobalConstant::Infinity,
            _ => return None,
        };
        let model = self.semantic();
        let reference = model.reference_of(id.node_id())?;
        if model.reference(reference).symbol.is_some() {
            return None;
        }
        // A strict function can still close over an outer `with` or a
        // binding introduced by sloppy eval. Require a strict program.
        model
            .scope(self.program_scope())
            .flags
            .contains(ScopeFlags::STRICT)
            .then_some(value)
    }
}
