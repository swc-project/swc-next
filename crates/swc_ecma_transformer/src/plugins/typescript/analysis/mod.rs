//! Builds the emission plan before any AST mutation.
//!
//! Enum constants determine removable uses, module dependencies propagate the
//! remaining runtime reads, and namespace instantiation consumes both results.

use rustc_hash::FxHashSet;
use swc_next_ecma_ast::{Ast, NodeId, Program, SymbolId, TsEnumMember, VisitWith};
use swc_next_ecma_semantic::{Semantic, SymbolFlags};

use self::{
    collector::AnalysisCollector, enums::EnumAnalysis, modules::ModuleAnalysis,
    namespaces::NamespaceAnalysis,
};
use super::TypeScriptOptions;
mod availability;
mod collector;
mod constants;
mod enums;
mod jsx;
mod modules;
mod namespaces;

pub(super) use constants::{EnumMemberValue, TsEnumConstantValue};
pub(super) use jsx::dependencies as jsx_dependencies;

#[derive(Default)]
pub(super) struct TypeScriptAnalysis<'ast> {
    enums: EnumAnalysis<'ast>,
    modules: ModuleAnalysis,
    namespaces: NamespaceAnalysis,
}

impl<'ast> TypeScriptAnalysis<'ast> {
    pub(super) fn analyze(
        program: Program,
        ast: &Ast<'ast>,
        semantic: &Semantic<'ast>,
        options: &TypeScriptOptions,
        implicit_usage: FxHashSet<SymbolId>,
    ) -> Self {
        // Ordinary imports use semantic reference flags directly during lowering.
        // Only enums, namespaces and import-equals need a precomputed emission plan.
        let needs_plan = semantic.symbol_flags_slice().iter().any(|flags| {
            flags.intersects(
                SymbolFlags::REGULAR_ENUM
                    | SymbolFlags::CONST_ENUM
                    | SymbolFlags::VALUE_MODULE
                    | SymbolFlags::NAMESPACE_MODULE
                    | SymbolFlags::IMPORT_EQUALS,
            )
        });
        if !needs_plan {
            return Self {
                modules: ModuleAnalysis::with_implicit_usage(implicit_usage),
                ..Self::default()
            };
        }

        Self::build_runtime_plan(program, ast, semantic, options, implicit_usage)
    }

    // Keep collector storage out of the path that only erases types.
    #[inline(never)]
    fn build_runtime_plan(
        program: Program,
        ast: &Ast<'ast>,
        semantic: &Semantic<'ast>,
        options: &TypeScriptOptions,
        implicit_usage: FxHashSet<SymbolId>,
    ) -> Self {
        let mut collector = AnalysisCollector::new(ast, semantic, options);
        program.visit_with(&mut collector);

        let (enums, inlined_references) = EnumAnalysis::finish(
            ast,
            semantic,
            collector.enums,
            collector.modules.alias_targets(),
        );
        collector.modules.apply_enum_policy(ast, semantic, &enums);
        let modules = ModuleAnalysis::finish(
            collector.modules,
            semantic,
            inlined_references,
            implicit_usage,
        );
        let namespaces = NamespaceAnalysis::finish(
            ast,
            semantic,
            options,
            &enums,
            &modules,
            &collector.namespaces,
        );
        Self {
            enums,
            modules,
            namespaces,
        }
    }

    pub(super) fn value_is_erased(&self, symbol: SymbolId) -> bool {
        let target = self.modules.import_alias_target(symbol).unwrap_or(symbol);
        self.enums.is_removable(target)
    }

    pub(super) fn import_equals_is_erased(&self, node: NodeId) -> bool {
        self.modules.import_equals_is_erased(node)
    }

    pub(super) fn const_enum_is_removable(&self, symbol: SymbolId) -> bool {
        self.enums.is_removable(symbol)
    }

    pub(super) fn inline_const_enum_use(&self, node: NodeId) -> Option<TsEnumConstantValue<'ast>> {
        self.enums.inline_use(node)
    }

    pub(super) fn enum_member_value(&self, member: TsEnumMember) -> EnumMemberValue<'ast> {
        self.enums.member_value(member)
    }

    pub(super) fn namespace_is_instantiated(&self, declaration: NodeId) -> bool {
        self.namespaces.is_instantiated(declaration)
    }

    pub(super) fn has_merged_runtime_bindings(&self) -> bool {
        self.namespaces.has_merged_runtime_bindings()
    }

    pub(super) fn has_runtime_usage(
        &self,
        symbol: SymbolId,
        model: &swc_next_ecma_semantic::ScopeModel<'_>,
    ) -> bool {
        self.modules.has_implicit_usage(symbol)
            || model
                .uses(symbol)
                .iter()
                .any(|&id| self.modules.has_runtime_reference(model.reference(id)))
    }
}
