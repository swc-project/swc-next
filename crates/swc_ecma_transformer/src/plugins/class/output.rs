//! A class binding becomes visible only after all static initialization
//! succeeds. Keep a named class expression for the immutable inner binding
//! and initialize the original outer binding with the completed value.
use crate::context::{Anchor, TransformCtx};
use rustc_hash::FxHashSet;
use swc_next_ecma_ast::{
    BindingIdentifier, Class, ClassType, DUMMY_SP, Decl, Expr, ImportOrExportKind,
    ModuleExportName, NodeKindData, Stmt, SubRange, VariableKind,
};
use swc_next_ecma_semantic::SymbolFlags;

pub(crate) enum Output {
    Keep,
    Expression(Expr),
    Declaration(Decl),
}

impl Output {
    pub(super) fn declaration(
        class: Class,
        init: Stmt,
        value: Expr,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Self {
        class.set_class_type(ctx.ast, ClassType::ClassExpression);
        let parent = ctx.parent().expect("class declaration parent");
        let Some(outer) = class.id(ctx.ast) else {
            let NodeKindData::ExportDefaultDeclaration(export) = ctx.ast.kind_data(parent) else {
                return Self::Keep;
            };
            ctx.inject_statement(
                ctx.ast.root_program().node_id(),
                init,
                Anchor::Before(Stmt::ExportDefaultDeclaration(export)),
            );
            return Self::Expression(value);
        };
        inner_name(class, outer, ctx);
        let stmt = ctx.binding_statement(VariableKind::Let, outer, Some(value));
        let (container, anchor) = match ctx.ast.kind_data(parent) {
            NodeKindData::ExportNamedDeclaration(export) => (
                ctx.ast.root_program().node_id(),
                Stmt::ExportNamedDeclaration(export),
            ),
            NodeKindData::ExportDefaultDeclaration(_) => {
                // Export the binding itself, so later assignments stay live.
                let name = ctx.ast.add_utf8("default");
                let default =
                    ModuleExportName::IdentifierName(ctx.ast.identifier_name(DUMMY_SP, name));
                let spec = ctx.export_specifier(outer, default);
                let export = ctx.add_node(|ast| {
                    let items = ast.add_sub_range([spec]);
                    ast.stmt_export_named_declaration(
                        DUMMY_SP,
                        None,
                        items,
                        None,
                        SubRange::empty(),
                        ImportOrExportKind::Value,
                    )
                });
                let root = ctx.ast.root_program().node_id();
                ctx.inject_statement(root, export, Anchor::After(stmt));
                (root, stmt)
            }
            _ => (parent, stmt),
        };
        ctx.inject_statement(container, init, Anchor::Before(anchor));
        Self::Declaration(stmt.as_declaration(ctx.ast).expect("class binding"))
    }
}

fn inner_name(class: Class, outer: BindingIdentifier, ctx: &mut TransformCtx<'_, '_>) {
    let name = outer.name(ctx.ast);
    let scope = ctx.current_scope();
    let inner = ctx.ast.binding_identifier(DUMMY_SP, name);
    let target = ctx.register_binding(
        scope,
        inner,
        SymbolFlags::CLASS | SymbolFlags::CLASS_EXPRESSION,
    );
    class.set_id(ctx.ast, Some(inner));
    let Some(symbol) = ctx.semantic().symbol_of(outer.node_id()) else {
        return;
    };
    let mut uses = FxHashSet::default();
    let model = ctx.semantic();
    for &id in model.uses(symbol) {
        let mut current = Some(model.reference(id).scope);
        while let Some(owner) = current {
            if owner == scope {
                uses.insert(id);
                break;
            }
            current = model.scope(owner).parent;
        }
    }
    if !uses.is_empty() {
        ctx.split_binding_uses(symbol, target, |id| uses.contains(&id));
    }
}
