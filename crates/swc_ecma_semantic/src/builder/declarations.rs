use swc_next_ecma_ast::{
    Ast, Diagnostic, FormalParameterKind, NodeId, NodeKind, NodeKindData, ScopeId,
};

use crate::{
    Declaration, DeclarationId, Semantic, SymbolFlags, SymbolId,
    binder::{Excludes, merge_symbol_flags, ts_declaration_spaces},
    ecmascript,
    scope::{ScopeFlags, ScopeKind},
};

/// Checks redeclaration errors after building `Semantic`, inspecting only
/// redeclared symbols and sparse conflict tables instead of every binding.
#[cold]
#[inline(never)]
pub(super) fn check_redeclarations(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let before = diagnostics.len();
    let reported_decls = check_same_symbol_redeclarations(ast, semantic, diagnostics);
    check_ts_namespace_visibility_conflicts(ast, semantic, diagnostics);
    check_outer_parameter_conflicts(ast, semantic, &reported_decls, diagnostics);
    check_hoisting_var_conflicts(ast, semantic, diagnostics);
    if diagnostics.len() > before && diagnostics.len() > 1 {
        // Stable insertion sort keeps code small (avoids driftsort bloat) and
        // preserves source order across deferred redeclaration sub-passes.
        for i in 1..diagnostics.len() {
            let mut j = i;
            while j > 0 && diagnostics[j - 1].span.start > diagnostics[j].span.start {
                diagnostics.swap(j - 1, j);
                j -= 1;
            }
        }
    }
}

fn check_same_symbol_redeclarations(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<DeclarationId> {
    let mut reported_decls = Vec::new();
    if semantic.redeclarations.is_empty() {
        return reported_decls;
    }
    let is_ts = ast.is_ts();
    let is_module = ast.is_module();

    let mut entries: Vec<(DeclarationId, SymbolId)> = semantic
        .redeclarations
        .iter()
        .filter_map(|(&symbol_id, rest)| {
            rest.first().map(|&first_redecl| (first_redecl, symbol_id))
        })
        .collect();
    entries.sort_unstable_by_key(|&(first_redecl, _)| first_redecl);

    for (_, symbol_id) in entries {
        let symbol = semantic.symbol(symbol_id);
        let name = ast.get_wtf8(symbol.name).as_bytes();
        let Some(rest) = semantic.redeclarations.get(&symbol_id) else {
            continue;
        };

        // Filter out synthetic Annex B companion `var` declarations (added after
        // traversal with `record_node = false`), which never produce early errors.
        let mut real_decls = std::iter::once(symbol.declaration)
            .chain(rest.iter().copied())
            .map(|id| (id, semantic.declaration(id)))
            .filter(|&(_, decl)| semantic.symbol_of(decl.node) == Some(symbol_id));
        let Some((_, first_decl)) = real_decls.next() else {
            continue;
        };

        let mut accumulated_flags = first_decl.flags;
        let mut has_non_ambient_class = first_decl.flags.contains(SymbolFlags::CLASS)
            && !first_decl.flags.contains(SymbolFlags::AMBIENT);
        let mut has_exported_seen = first_decl.flags.contains(SymbolFlags::EXPORTED);
        let mut seen_decls: Vec<Declaration> = Vec::new();
        seen_decls.push(first_decl);

        for (decl_id, decl) in real_decls {
            let flags = decl.flags;
            let target = decl.scope;
            let excludes = declaration_excludes(ast, semantic, decl);

            let mut reported = false;
            if is_ts
                && (flags.contains(SymbolFlags::EXPORTED) || has_exported_seen)
                && !flags.contains(SymbolFlags::IS_DEFAULT)
            {
                let incoming_exported = flags.contains(SymbolFlags::EXPORTED);
                let incoming_spaces = ts_declaration_spaces(flags);
                if !incoming_spaces.is_empty()
                    && seen_decls.iter().any(|prev| {
                        prev.scope == target
                            && !prev.flags.contains(SymbolFlags::IS_DEFAULT)
                            && prev.flags.contains(SymbolFlags::EXPORTED) != incoming_exported
                            && ts_declaration_spaces(prev.flags).intersects(incoming_spaces)
                    })
                {
                    super::push_redeclaration(
                        diagnostics,
                        ast,
                        name,
                        decl.node,
                        first_decl.node,
                        accumulated_flags,
                    );
                    reported = true;
                }
            }

            if !reported {
                let import_value_conflict = !is_ts
                    && is_module
                    && target == ScopeId::MODULE
                    && ((flags.contains(SymbolFlags::IMPORT)
                        && accumulated_flags.in_value_space())
                        || (flags.in_value_space()
                            && accumulated_flags.contains(SymbolFlags::IMPORT)));
                let declaration_conflict =
                    accumulated_flags.intersects(excludes) || import_value_conflict;
                let invalid_class_function_merge = !declaration_conflict
                    && is_ts
                    && flags.intersects(SymbolFlags::FUNCTION | SymbolFlags::CLASS)
                    && accumulated_flags.intersects(SymbolFlags::FUNCTION | SymbolFlags::CLASS)
                    && has_class_function_conflict(has_non_ambient_class, flags, accumulated_flags);

                if declaration_conflict || invalid_class_function_merge {
                    super::push_redeclaration(
                        diagnostics,
                        ast,
                        name,
                        decl.node,
                        first_decl.node,
                        accumulated_flags,
                    );
                    reported = true;
                } else if accumulated_flags.contains(SymbolFlags::PARAMETER)
                    && flags.contains(SymbolFlags::PARAMETER)
                {
                    let scope = semantic.scope(target);
                    if let Some(parameters) = formal_parameters_of_scope(ast, scope.node) {
                        let kind = parameters.kind(ast);
                        let must_be_unique = scope.flags.contains(ScopeFlags::STRICT)
                            || matches!(
                                kind,
                                FormalParameterKind::UniqueFormalParameters
                                    | FormalParameterKind::ArrowFormalParameters
                            )
                            || ecmascript::find_non_simple_parameter(ast, parameters).is_some();
                        if must_be_unique {
                            super::push_redeclaration(
                                diagnostics,
                                ast,
                                name,
                                decl.node,
                                first_decl.node,
                                accumulated_flags,
                            );
                            reported = true;
                        }
                    }
                }
            }

            if reported {
                reported_decls.push(decl_id);
            }

            if !accumulated_flags.intersects(excludes) {
                accumulated_flags = merge_symbol_flags(accumulated_flags, flags);
            }
            if flags.contains(SymbolFlags::CLASS) && !flags.contains(SymbolFlags::AMBIENT) {
                has_non_ambient_class = true;
            }
            has_exported_seen |= flags.contains(SymbolFlags::EXPORTED);
            seen_decls.push(decl);
        }
    }
    reported_decls
}

fn check_ts_namespace_visibility_conflicts(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if !ast.is_ts() || semantic.ts_scope_containers.is_empty() {
        return;
    }

    let mut conflicts: Vec<(DeclarationId, &[u8], NodeId, NodeId, SymbolFlags)> = Vec::new();

    for (&body_scope, &range) in &semantic.ts_scope_containers {
        let local_map = &semantic.scope_maps[body_scope];
        if local_map.is_empty() {
            continue;
        }
        let start = range.start as usize;
        let end = start + range.len as usize;
        for container in &semantic.ts_containers[start..end] {
            let Some(member_map) = semantic.ts_namespace_members.get(&container.owner) else {
                continue;
            };
            for local_sym in local_map.values() {
                let local_symbol = semantic.symbol(local_sym);
                let local_first = semantic.declaration(local_symbol.declaration);
                if semantic.symbol_of(local_first.node) != Some(local_sym) {
                    continue;
                }
                let name = ast.get_wtf8(local_symbol.name).as_bytes();
                let Some(shared_sym) = member_map.get(name) else {
                    continue;
                };
                if shared_sym == local_sym {
                    continue;
                }
                let shared_symbol = semantic.symbol(shared_sym);
                let shared_first = semantic.declaration(shared_symbol.declaration);
                if semantic.symbol_of(shared_first.node) != Some(shared_sym) {
                    continue;
                }
                let local_spaces = ts_declaration_spaces(local_symbol.flags);
                let shared_spaces = ts_declaration_spaces(shared_symbol.flags);
                if local_spaces.is_empty() || shared_spaces.is_empty() {
                    continue;
                }
                let shared_in_scope = semantic
                    .declaration_ids(shared_sym)
                    .map(|id| (id, semantic.declaration(id)))
                    .find(|(_, d)| {
                        d.scope == body_scope
                            && !d.flags.contains(SymbolFlags::IS_DEFAULT)
                            && local_spaces.intersects(ts_declaration_spaces(d.flags))
                    });
                let Some((shared_id, shared_decl)) = shared_in_scope else {
                    continue;
                };
                if local_symbol.declaration < shared_id {
                    conflicts.push((
                        shared_id,
                        name,
                        shared_decl.node,
                        local_first.node,
                        local_symbol.flags,
                    ));
                } else {
                    conflicts.push((
                        local_symbol.declaration,
                        name,
                        local_first.node,
                        shared_decl.node,
                        shared_decl.flags,
                    ));
                }
            }
        }
    }

    conflicts.sort_unstable_by_key(|&(decl_id, ..)| decl_id);
    for (_, name, node, existing_node, existing_flags) in conflicts {
        super::push_redeclaration(diagnostics, ast, name, node, existing_node, existing_flags);
    }
}

fn check_outer_parameter_conflicts(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    reported_decls: &[DeclarationId],
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut conflicts: Vec<(DeclarationId, &[u8], NodeId, NodeId, SymbolFlags)> = Vec::new();

    for entry in semantic.iter_scopes() {
        let scope_id = entry.id;
        let scope = entry.scope;
        let Some(outer) = scope.parent else {
            continue;
        };
        let outer_holds_parameters = match scope.kind {
            ScopeKind::FunctionBody => true,
            ScopeKind::Block => match ast.kind_data(semantic.scope(outer).node) {
                NodeKindData::CatchClause(catch) => catch.body(ast).node_id() == scope.node,
                _ => false,
            },
            _ => false,
        };
        if !outer_holds_parameters {
            continue;
        }
        let body_map = &semantic.scope_maps[scope_id];
        if body_map.is_empty() {
            continue;
        }
        let outer_map = &semantic.scope_maps[outer];
        if outer_map.is_empty() {
            continue;
        }
        for sym_id in body_map.values() {
            let sym = semantic.symbol(sym_id);
            let name = ast.get_wtf8(sym.name).as_bytes();
            let Some(outer_sym_id) = outer_map.get(name) else {
                continue;
            };
            let outer_sym = semantic.symbol(outer_sym_id);
            if !outer_sym
                .flags
                .intersects(SymbolFlags::PARAMETER | SymbolFlags::CATCH_VAR)
            {
                continue;
            }
            let outer_node = semantic.declaration(outer_sym.declaration).node;
            for decl_id in semantic.declaration_ids(sym_id) {
                if reported_decls.contains(&decl_id) {
                    continue;
                }
                let decl = semantic.declaration(decl_id);
                if decl.flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR) {
                    continue;
                }
                let excludes = declaration_excludes(ast, semantic, decl);
                if outer_sym.flags.intersects(excludes) {
                    conflicts.push((decl_id, name, decl.node, outer_node, outer_sym.flags));
                }
            }
        }
    }

    conflicts.sort_unstable_by_key(|&(decl_id, ..)| decl_id);
    for (_, name, node, existing_node, existing_flags) in conflicts {
        super::push_redeclaration(diagnostics, ast, name, node, existing_node, existing_flags);
    }
}

fn check_hoisting_var_conflicts(
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if semantic.hoisting_variables.is_empty() {
        return;
    }

    let mut conflicts: Vec<(DeclarationId, &[u8], NodeId, NodeId, SymbolFlags)> = Vec::new();

    for (&scope_id, hoisting_map) in &semantic.hoisting_variables {
        let block_map = &semantic.scope_maps[scope_id];
        if block_map.is_empty() {
            continue;
        }
        for (&name, &var_decl_id) in hoisting_map {
            let Some(block_sym_id) = block_map.get(name) else {
                continue;
            };
            let block_sym = semantic.symbol(block_sym_id);
            let var_decl = semantic.declaration(var_decl_id);

            let is_conflict = if block_sym.flags.is_block_scoped_like() {
                true
            } else if block_sym.flags.contains(SymbolFlags::CATCH_VAR) {
                let catch_node = semantic.scope(scope_id).node;
                if let NodeKindData::CatchClause(catch) = ast.kind_data(catch_node) {
                    !catch.param(ast).is_some_and(|param| {
                        ast.node_kind(param.node_id()) == NodeKind::BindingIdentifier
                    })
                } else {
                    false
                }
            } else {
                false
            };

            let mut reported_var = false;
            for block_decl_id in semantic.declaration_ids(block_sym_id) {
                let block_decl = semantic.declaration(block_decl_id);
                if var_decl_id < block_decl_id {
                    let excludes = declaration_excludes(ast, semantic, block_decl);
                    if excludes.contains(SymbolFlags::FUNCTION_SCOPED_VAR) {
                        conflicts.push((
                            block_decl_id,
                            name,
                            block_decl.node,
                            var_decl.node,
                            var_decl.flags,
                        ));
                    }
                } else if !reported_var && is_conflict {
                    reported_var = true;
                    conflicts.push((
                        var_decl_id,
                        name,
                        var_decl.node,
                        block_decl.node,
                        block_sym.flags,
                    ));
                }
            }
        }
    }

    conflicts.sort_unstable_by_key(|&(decl_id, ..)| decl_id);
    for (_, name, node, existing_node, existing_flags) in conflicts {
        super::push_redeclaration(diagnostics, ast, name, node, existing_node, existing_flags);
    }
}

#[inline]
fn has_class_function_conflict(
    has_non_ambient_class: bool,
    incoming: SymbolFlags,
    existing: SymbolFlags,
) -> bool {
    if incoming.contains(SymbolFlags::CLASS) {
        return !incoming.contains(SymbolFlags::AMBIENT)
            && existing.contains(SymbolFlags::FUNCTION);
    }
    incoming.contains(SymbolFlags::FUNCTION)
        && existing.contains(SymbolFlags::CLASS)
        && has_non_ambient_class
}

fn formal_parameters_of_scope(
    ast: &Ast<'_>,
    scope_node: NodeId,
) -> Option<swc_next_ecma_ast::FormalParameters> {
    match ast.kind_data(scope_node) {
        NodeKindData::Function(function) => Some(function.params(ast)),
        NodeKindData::ArrowFunctionExpression(arrow) => Some(arrow.params(ast)),
        NodeKindData::TsFunction(function) => Some(function.params(ast)),
        NodeKindData::TsFunctionType(function) => Some(function.params(ast)),
        NodeKindData::TsConstructorType(ctor) => Some(ctor.params(ast)),
        NodeKindData::TsMethodSignature(method) => Some(method.params(ast)),
        NodeKindData::TsCallSignatureDeclaration(call) => Some(call.params(ast)),
        NodeKindData::TsConstructSignatureDeclaration(ctor) => Some(ctor.params(ast)),
        _ => None,
    }
}

fn declaration_excludes(ast: &Ast<'_>, semantic: &Semantic<'_>, decl: Declaration) -> SymbolFlags {
    let flags = decl.flags;
    let is_ts = ast.is_ts();
    let scope = semantic.scope(decl.scope);
    let scope_kind = scope.kind;

    if flags.contains(SymbolFlags::CATCH_VAR) {
        return Excludes::CATCH_VAR;
    }
    if flags.contains(SymbolFlags::PARAMETER) {
        return Excludes::PARAMETER;
    }
    if flags.contains(SymbolFlags::FUNCTION_SCOPED_VAR) {
        let mut excludes = Excludes::FUNCTION_SCOPED_VAR;
        if !is_ts && scope_kind != ScopeKind::Module {
            excludes.remove(SymbolFlags::FUNCTION);
        }
        return excludes;
    }
    if flags.contains(SymbolFlags::BLOCK_SCOPED_VAR) {
        return Excludes::BLOCK_SCOPED_VAR;
    }
    if flags.contains(SymbolFlags::FUNCTION) {
        if !flags.contains(SymbolFlags::FUNCTION_IMPLEMENTATION) {
            return Excludes::FUNCTION;
        }
        let is_declaration = !flags.contains(SymbolFlags::FUNCTION_EXPRESSION);
        let branch_local = flags.contains(SymbolFlags::ANNEX_B_IF_FUNCTION);
        let ordinary = !flags.contains(SymbolFlags::NON_ANNEX_B_FUNCTION);
        let strict = scope.flags.contains(ScopeFlags::STRICT);
        let annex_b_block_function = is_declaration
            && (scope_kind == ScopeKind::Block || branch_local)
            && !strict
            && ordinary;
        let hoist_scope = scope_kind.is_hoist_target() && scope_kind != ScopeKind::Module;
        return Excludes::FUNCTION
            .with(SymbolFlags::CLASS, !is_ts)
            .with(SymbolFlags::FUNCTION_SCOPED_VAR, is_ts || !hoist_scope)
            .with(
                SymbolFlags::FUNCTION_IMPLEMENTATION,
                !hoist_scope && !annex_b_block_function,
            )
            .with(SymbolFlags::NON_ANNEX_B_FUNCTION, annex_b_block_function);
    }
    if flags.contains(SymbolFlags::CLASS) {
        return if is_ts {
            Excludes::CLASS
        } else {
            Excludes::JS_CLASS
        };
    }
    if flags.intersects(SymbolFlags::ANY_IMPORT) {
        return Excludes::IMPORT_BINDING;
    }
    if flags.contains(SymbolFlags::INTERFACE) {
        return Excludes::INTERFACE;
    }
    if flags.contains(SymbolFlags::TYPE_ALIAS) {
        return Excludes::TYPE_ALIAS;
    }
    if flags.contains(SymbolFlags::CONST_ENUM) {
        return Excludes::CONST_ENUM;
    }
    if flags.contains(SymbolFlags::REGULAR_ENUM) {
        return Excludes::REGULAR_ENUM;
    }
    if flags.contains(SymbolFlags::VALUE_MODULE) {
        return Excludes::VALUE_MODULE;
    }
    if flags.contains(SymbolFlags::NAMESPACE_MODULE) {
        return Excludes::NAMESPACE_MODULE;
    }
    if flags.contains(SymbolFlags::TYPE_PARAMETER) {
        return Excludes::TYPE_PARAMETER;
    }
    if flags.contains(SymbolFlags::ENUM_MEMBER) {
        return Excludes::ENUM_MEMBER;
    }
    SymbolFlags::NONE
}
