use rustc_hash::{FxHashMap, FxHashSet};

use swc_next_ecma_ast::{
    Ast, ImportOrExportKind, NodeId, ScopeId, SymbolId, TsImportEqualsDeclaration,
};
use swc_next_ecma_semantic::{ReferenceSpace, Semantic, SymbolFlags, scope::ScopeKind};

use super::super::TypeScriptOptions;

pub(super) struct ModuleCollector {
    initializer_references: FxHashSet<NodeId>,
    erased_aliases: FxHashSet<NodeId>,
    collect_runtime_usage: bool,
    alias_dependencies: FxHashMap<SymbolId, AliasDependency>,
    alias_targets: FxHashMap<SymbolId, Option<SymbolId>>,
}

struct AliasDependency {
    declaration: NodeId,
    targets: Vec<SymbolId>,
    scope: ScopeId,
    global: bool,
}

impl ModuleCollector {
    pub(super) fn new(options: &TypeScriptOptions) -> Self {
        Self {
            initializer_references: FxHashSet::default(),
            erased_aliases: FxHashSet::default(),
            collect_runtime_usage: !options.verbatim_module_syntax,
            alias_dependencies: FxHashMap::default(),
            alias_targets: FxHashMap::default(),
        }
    }

    pub(super) fn alias_targets(&self) -> &FxHashMap<SymbolId, Option<SymbolId>> {
        &self.alias_targets
    }

    pub(super) fn apply_enum_policy(
        &mut self,
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
        enums: &super::enums::EnumAnalysis<'_>,
    ) {
        let alias_targets = &self.alias_targets;
        self.alias_dependencies.retain(|&alias, dependency| {
            let terminal = resolve_import_alias_target(alias_targets, alias);
            let name = ast.get_wtf8(semantic.symbol_name(alias)).as_bytes();
            let has_value =
                semantic.lookup(dependency.scope, name, ReferenceSpace::Value) == Some(alias);
            let erased = !has_value || terminal.is_some_and(|target| enums.is_removable(target));
            if erased {
                self.erased_aliases.insert(dependency.declaration);
                return false;
            }
            if let Some(target) = terminal
                && !dependency.targets.contains(&target)
            {
                dependency.targets.push(target);
            }
            true
        });
    }

    pub(super) fn record_import_equals(
        &mut self,
        declaration: TsImportEqualsDeclaration,
        ast: &Ast<'_>,
        semantic: &Semantic<'_>,
    ) {
        let alias = semantic.symbol_of(declaration.id(ast).node_id());
        let reference = semantic.import_equals_reference(ast, declaration);
        let target_reference = semantic.import_equals_target_reference(ast, declaration);
        if let Some(alias) = alias {
            // Only standalone import-equals declarations forward uniquely.
            if semantic.declarations(alias).len() == 1 {
                let direct_target = target_reference.and_then(|id| semantic.reference(id).symbol);
                self.alias_targets.insert(alias, direct_target);
            }
        }
        if self.collect_runtime_usage
            && let Some(reference) = reference
        {
            self.initializer_references
                .insert(semantic.reference(reference).node);
        }
        let explicit_type = declaration.import_kind(ast) == ImportOrExportKind::Type;
        let ambient_or_erased = self.collect_runtime_usage
            && reference.is_some_and(|id| !semantic.reference(id).flags.is_read());
        if explicit_type || ambient_or_erased {
            self.erased_aliases.insert(declaration.node_id());
            return;
        }
        if !self.collect_runtime_usage {
            return;
        }
        let (Some(alias), Some(reference)) = (alias, reference) else {
            return;
        };
        // A script's global aliases can be read by other scripts. The initializer
        // reference belongs to the declaration's lexical scope, even when its
        // target resolves to a symbol in another scope.
        let scope = semantic.reference(reference).scope;
        let global = semantic.scope(scope).kind == ScopeKind::Global;
        let targets: Vec<_> = semantic
            .reference_value_target(reference)
            .into_iter()
            .collect();
        self.alias_dependencies.insert(
            alias,
            AliasDependency {
                declaration: declaration.node_id(),
                targets,
                scope,
                global,
            },
        );
    }
}

pub(super) fn resolve_import_alias_target(
    alias_targets: &FxHashMap<SymbolId, Option<SymbolId>>,
    symbol: SymbolId,
) -> Option<SymbolId> {
    let mut current = (*alias_targets.get(&symbol)?)?;
    let mut visited = [symbol; 8];
    let mut visited_len = 1usize;
    let mut overflow = Vec::new();
    while let Some(&next) = alias_targets.get(&current) {
        let next = next?;
        if visited[..visited_len].contains(&current) || overflow.contains(&current) {
            return None;
        }
        if visited_len < visited.len() {
            visited[visited_len] = current;
            visited_len += 1;
        } else {
            overflow.push(current);
        }
        current = next;
    }
    Some(current)
}

#[derive(Default)]
pub(super) struct ModuleAnalysis {
    ignored_references: FxHashSet<NodeId>,
    erased_aliases: FxHashSet<NodeId>,
    propagated_runtime_usage: FxHashSet<SymbolId>,
    alias_targets: FxHashMap<SymbolId, Option<SymbolId>>,
}

impl ModuleAnalysis {
    pub(super) fn with_implicit_usage(usage: FxHashSet<SymbolId>) -> Self {
        Self {
            propagated_runtime_usage: usage,
            ..Self::default()
        }
    }

    pub(super) fn finish(
        collector: ModuleCollector,
        semantic: &Semantic<'_>,
        mut ignored_references: FxHashSet<NodeId>,
        implicit_usage: FxHashSet<SymbolId>,
    ) -> Self {
        ignored_references.extend(collector.initializer_references);
        let mut analysis = Self {
            erased_aliases: collector.erased_aliases,
            ignored_references,
            alias_targets: collector.alias_targets,
            ..Self::with_implicit_usage(implicit_usage)
        };
        if !collector.collect_runtime_usage {
            return analysis;
        }
        let mut worklist: Vec<_> = analysis.propagated_runtime_usage.iter().copied().collect();
        for (&alias, dependency) in &collector.alias_dependencies {
            if dependency.global
                || semantic.symbol_flags(alias).contains(SymbolFlags::EXPORTED)
                || analysis.has_direct_runtime_usage(alias, semantic)
            {
                analysis.propagated_runtime_usage.insert(alias);
                worklist.push(alias);
            }
        }

        while let Some(alias) = worklist.pop() {
            let Some(dependency) = collector.alias_dependencies.get(&alias) else {
                continue;
            };
            for &target in &dependency.targets {
                if analysis.propagated_runtime_usage.insert(target) {
                    worklist.push(target);
                }
            }
        }
        analysis
    }

    pub(super) fn import_alias_target(&self, symbol: SymbolId) -> Option<SymbolId> {
        resolve_import_alias_target(&self.alias_targets, symbol)
    }

    pub(super) fn import_equals_is_erased(&self, node: NodeId) -> bool {
        self.erased_aliases.contains(&node)
    }

    pub(super) fn has_runtime_usage(&self, symbol: SymbolId, semantic: &Semantic<'_>) -> bool {
        self.propagated_runtime_usage.contains(&symbol)
            || self.has_direct_runtime_usage(symbol, semantic)
    }

    pub(super) fn has_runtime_reference(
        &self,
        reference: swc_next_ecma_semantic::Reference,
    ) -> bool {
        !self.ignored_references.contains(&reference.node)
            && (reference.flags.is_read() || reference.flags.is_write())
    }

    pub(super) fn has_implicit_usage(&self, symbol: SymbolId) -> bool {
        self.propagated_runtime_usage.contains(&symbol)
    }

    fn has_direct_runtime_usage(&self, symbol: SymbolId, semantic: &Semantic<'_>) -> bool {
        semantic
            .uses(symbol)
            .iter()
            .any(|&reference| self.has_runtime_reference(semantic.reference(reference)))
    }
}
