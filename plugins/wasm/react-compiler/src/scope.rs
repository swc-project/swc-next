use react_compiler_ast::scope::*;
use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    Ast, ImportDeclarationSpecifierData as Spec, ModuleExportNameData, NodeKind, StmtData,
};
use swc_next_ecma_semantic::{Semantic, SymbolFlags as F, scope::ScopeKind as K};

pub(super) fn scope_info(ast: &Ast, semantic: &Semantic) -> ScopeInfo {
    let mut out = ScopeInfo {
        scopes: vec![],
        bindings: vec![],
        program_scope: ScopeId(0),
        node_to_scope: Default::default(),
        node_to_scope_end: Default::default(),
        node_id_to_scope: Default::default(),
        ref_node_id_to_binding: Default::default(),
        reference_to_binding: Default::default(),
    };
    let root = ast.root_program();
    let mut scope_ids = Vec::new();
    for (_, s) in semantic.scopes().iter_enumerated() {
        let s = *s;
        let parent = s.parent.map(|id| scope_ids[id.index()]);
        if s.node == root.node_id() && parent.is_some()
            || matches!(
                s.kind,
                K::TsTypeParameters
                    | K::TsSignatureParameter
                    | K::TsSignatureReturn
                    | K::TsConditionalExtends
                    | K::TsInferConstraint
                    | K::ClassDecorator
            )
        {
            scope_ids.push(parent.unwrap());
            continue;
        }
        let id = ScopeId(out.scopes.len() as u32);
        scope_ids.push(id);
        let kind = match s.kind {
            K::Global | K::Module => ScopeKind::Program,
            K::Function => ScopeKind::Function,
            K::Class | K::StaticBlock => ScopeKind::Class,
            _ => match ast.node_kind(s.node) {
                NodeKind::ForStatement | NodeKind::ForInStatement | NodeKind::ForOfStatement => {
                    ScopeKind::For
                }
                NodeKind::SwitchStatement => ScopeKind::Switch,
                NodeKind::CatchClause => ScopeKind::Catch,
                _ => ScopeKind::Block,
            },
        };
        out.scopes.push(ScopeData {
            id,
            parent,
            kind,
            bindings: Default::default(),
        });
        let span = ast.span(s.node);
        out.node_to_scope.insert(span.start, id);
        out.node_to_scope_end.insert(span.start, span.end);
        out.node_id_to_scope.insert(s.node.raw(), id);
    }
    let mut imports = FxHashMap::default();
    for s in root.body(ast).iter() {
        let StmtData::ImportDeclaration(d) = ast.stmt_data(ast.get_node_in_sub_range(s)) else {
            continue;
        };
        let source = ast.get_wtf8(d.source(ast).value(ast)).to_string_lossy();
        for s in d.specifiers(ast).iter() {
            let (local, kind, imported) = match ast
                .import_declaration_specifier_data(ast.get_node_in_sub_range(s))
            {
                Spec::ImportSpecifier(s) => (
                    s.local(ast),
                    ImportBindingKind::Named,
                    Some(match ast.module_export_name_data(s.imported(ast)) {
                        ModuleExportNameData::IdentifierName(i) => {
                            ast.get_utf8(i.name(ast)).to_string()
                        }
                        ModuleExportNameData::StringLiteral(i) => {
                            ast.get_wtf8(i.value(ast)).to_string_lossy().into_owned()
                        }
                    }),
                ),
                Spec::ImportDefaultSpecifier(s) => (s.local(ast), ImportBindingKind::Default, None),
                Spec::ImportNamespaceSpecifier(s) => {
                    (s.local(ast), ImportBindingKind::Namespace, None)
                }
            };
            imports.insert(
                local.node_id(),
                ImportBindingData {
                    source: source.to_string(),
                    kind,
                    imported,
                },
            );
        }
    }
    let mut symbols = FxHashMap::default();
    for sym_id in semantic.symbol_ids() {
        let f = semantic.symbol_flags(sym_id);
        let in_value_scope = f.intersects(F::VALUE_SPACE | F::IMPORT);
        if !in_value_scope && !f.contains(F::TYPE_IMPORT) {
            continue;
        }
        let decl = semantic.declaration(semantic.symbol_declaration(sym_id));
        let scope = scope_ids[decl.scope.index()];
        let name = ast
            .get_wtf8(semantic.symbol_name(sym_id))
            .to_string_lossy()
            .into_owned();
        let id = BindingId(out.bindings.len() as u32);
        let kind = if !in_value_scope {
            BindingKind::Unknown
        } else if f.contains(F::IMPORT) {
            BindingKind::Module
        } else if f.contains(F::CATCH_VAR) {
            BindingKind::Let
        } else if f.contains(F::PARAMETER) {
            BindingKind::Param
        } else if f.contains(F::CONST_VAR) {
            BindingKind::Const
        } else if f.contains(F::BLOCK_SCOPED_VAR) {
            BindingKind::Let
        } else if f.contains(F::FUNCTION_SCOPED_VAR) {
            BindingKind::Var
        } else if f.contains(F::FUNCTION) && !f.contains(F::FUNCTION_EXPRESSION) {
            BindingKind::Hoisted
        } else {
            BindingKind::Local
        };
        // The compiler seeds generated names from the binding list. Type-only
        // imports reserve their names there, outside the value lookup maps.
        let import = if in_value_scope {
            out.scopes[scope.0 as usize]
                .bindings
                .insert(name.clone(), id);
            symbols.insert(sym_id, id);
            imports.remove(&decl.node)
        } else {
            None
        };
        out.bindings.push(BindingData {
            id,
            name,
            kind,
            scope,
            declaration_type: "BindingIdentifier".into(),
            declaration_start: Some(ast.span(decl.node).start),
            declaration_node_id: Some(decl.node.raw()),
            import,
        });
    }
    for entry in semantic.iter_references() {
        let r = entry.reference;
        if let Some(id) = r.symbol.and_then(|s| symbols.get(&s)) {
            out.ref_node_id_to_binding.insert(r.node.raw(), *id);
        }
    }
    for entry in semantic.iter_declarations() {
        let d = entry.declaration;
        if let Some(id) = symbols.get(&d.symbol) {
            out.ref_node_id_to_binding.insert(d.node.raw(), *id);
        }
    }
    for slot in root.body(ast).iter() {
        if let StmtData::ExportDefaultDeclaration(export) =
            ast.stmt_data(ast.get_node_in_sub_range(slot))
            && let swc_next_ecma_ast::ExportDefaultDeclarationKindData::Function(f) =
                ast.export_default_declaration_kind_data(export.declaration(ast))
            && let Some(ident) = f.id(ast)
            && let Some(&id) = out.ref_node_id_to_binding.get(&ident.node_id().raw())
        {
            out.ref_node_id_to_binding
                .insert(export.node_id().raw(), id);
        }
    }
    out
}
