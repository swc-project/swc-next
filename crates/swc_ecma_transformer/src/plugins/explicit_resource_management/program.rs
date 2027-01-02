//! Keep the module interface and hoisted functions outside the disposal
//! region. Initializers run in source order, including default exports.
use rustc_hash::FxHashSet;
use swc_next_ecma_ast::{
    Ast, BindingIdentifier, Class, DUMMY_SP, Decl, DeclData, ExportDefaultDeclarationKindData,
    ExportSpecifier, Expr, IdentifierReference, ImportOrExportKind, ModuleExportName, Program,
    Stmt, StmtData, SubRange, SymbolId, VariableKind, Visit, VisitWith,
};
use swc_next_ecma_semantic::SymbolFlags;

use super::{AsyncFunctions, BoundIdentifier, Resources, TransformCtx};
use crate::plugins::class;

impl Resources {
    pub(crate) fn exit_program(
        &mut self,
        node: Program,
        functions: &AsyncFunctions,
        ctx: &mut TransformCtx<'_, '_>,
    ) {
        let Some(frame) = self.take(node.node_id()) else {
            return;
        };
        let mut body = ModuleBody::default();
        let mut protecting = false;
        for slot in node.body(ctx.ast).iter() {
            let stmt = ctx.ast.get_node_in_sub_range(slot);
            protecting |= stmt.node_id() == frame.first;
            if protecting {
                body.push(stmt, ctx);
            } else {
                body.outer.push(stmt);
            }
        }
        body.expose_bindings(ctx);
        let statements = ctx.ast.add_sub_range(body.guarded);
        let guarded = frame.guard(statements, functions, ctx);
        body.outer.extend([frame.init, guarded]);
        let list = ctx.ast.add_sub_range(body.outer);
        node.set_body(ctx.ast, list);
    }
}

#[derive(Default)]
struct ModuleBody {
    outer: Vec<Stmt>,
    guarded: Vec<Stmt>,
}

impl ModuleBody {
    fn push(&mut self, stmt: Stmt, ctx: &mut TransformCtx<'_, '_>) {
        match ctx.ast.stmt_data(stmt) {
            StmtData::ImportDeclaration(_) | StmtData::ExportAllDeclaration(_) => {
                self.outer.push(stmt)
            }
            StmtData::Declaration(decl) if decl.is_function(ctx.ast) => self.outer.push(stmt),
            StmtData::ExportNamedDeclaration(export) => {
                if let Some(decl) = export.declaration(ctx.ast) {
                    match ctx.ast.decl_data(decl) {
                        DeclData::VariableDeclaration(var) => {
                            ctx.variable_export_specifiers(export, var)
                        }
                        DeclData::Class(class) => {
                            let Some(id) = class.id(ctx.ast) else { return };
                            let specifier = specifier(id, id.name(ctx.ast), ctx);
                            let specifiers = ctx.ast.add_sub_range([specifier]);
                            export.set_specifiers(ctx.ast, specifiers);
                            export.set_declaration(ctx.ast, None);
                        }
                        _ => {
                            self.outer.push(stmt);
                            return;
                        }
                    }
                    self.guarded.push(Stmt::Declaration(decl));
                }
                self.outer.push(stmt);
            }
            StmtData::ExportDefaultDeclaration(export) => {
                let default = ctx.ast.add_utf8("default");
                let (binding, value) = match ctx
                    .ast
                    .export_default_declaration_kind_data(export.declaration(ctx.ast))
                {
                    ExportDefaultDeclarationKindData::Class(class) => {
                        if let Some(id) = class.id(ctx.ast) {
                            (id, Stmt::Declaration(Decl::Class(class)))
                        } else {
                            ctx.convert_class_to_expression(class);
                            default_value(Expr::Class(class), ctx)
                        }
                    }
                    ExportDefaultDeclarationKindData::Expr(expr) => default_value(expr, ctx),
                    _ => {
                        self.outer.push(stmt);
                        return;
                    }
                };
                self.guarded.push(ctx.inherits_comments(value, stmt));
                let spec = specifier(binding, default, ctx);
                self.outer.push(ctx.add_node(|ast| {
                    let items = ast.add_sub_range([spec]);
                    ast.stmt_export_named_declaration(
                        DUMMY_SP,
                        None,
                        items,
                        None,
                        SubRange::empty(),
                        ImportOrExportKind::Value,
                    )
                }));
            }
            _ => self.guarded.push(stmt),
        }
    }

    // Only a top-level using declaration needs this check. Most bindings
    // can stay lexical inside the try, including resources used only there.
    fn expose_bindings(&mut self, ctx: &mut TransformCtx<'_, '_>) {
        let mut uses = OuterUses {
            ctx,
            names: FxHashSet::default(),
        };
        for &stmt in &self.outer {
            stmt.visit_with(&mut uses);
        }
        let names = uses.names;
        if names.is_empty() {
            return;
        }
        let exposed = |id: BindingIdentifier, ctx: &TransformCtx<'_, '_>| {
            ctx.semantic()
                .symbol_of(id.node_id())
                .is_some_and(|symbol| names.contains(&symbol))
        };
        for stmt in &mut self.guarded {
            let Some(decl) = stmt.as_declaration(ctx.ast) else {
                continue;
            };
            match ctx.ast.decl_data(decl) {
                DeclData::VariableDeclaration(var) => {
                    if var.declarators(ctx.ast).iter().any(|slot| {
                        let id = ctx.ast.get_node_in_sub_range(slot).id(ctx.ast);
                        ctx.binding_names(id).into_iter().any(|id| exposed(id, ctx))
                    }) {
                        var.set_kind(ctx.ast, VariableKind::Var);
                    }
                }
                DeclData::Class(class) if class.id(ctx.ast).is_some_and(|id| exposed(id, ctx)) => {
                    *stmt = expose_class(class, *stmt, ctx);
                }
                _ => {}
            }
        }
    }
}

fn specifier(
    id: BindingIdentifier,
    name: swc_next_ecma_ast::AstUtf8,
    ctx: &mut TransformCtx<'_, '_>,
) -> ExportSpecifier {
    let name = ModuleExportName::IdentifierName(ctx.ast.identifier_name(DUMMY_SP, name));
    ctx.export_specifier(id, name)
}

fn default_value(expr: Expr, ctx: &mut TransformCtx<'_, '_>) -> (BindingIdentifier, Stmt) {
    let temp = BoundIdentifier::named(
        ctx,
        ctx.program_scope(),
        "_default",
        SymbolFlags::FUNCTION_SCOPED_VAR,
    );
    let value = super::named(expr, "default", ctx);
    (temp.identifier, ctx.var_statement(temp.identifier, value))
}

fn expose_class(class: Class, original: Stmt, ctx: &mut TransformCtx<'_, '_>) -> Stmt {
    let Some(outer) = class.id(ctx.ast) else {
        return original;
    };
    ctx.convert_class_to_expression(class);
    if let Some(scope) = ctx.semantic().scope_of(class.node_id()) {
        ctx.in_scope(scope, |ctx| class::inner_name(class, outer, ctx));
    }
    let binding = ctx.var_statement(outer, Expr::Class(class));
    ctx.inherits_comments(binding, original)
}

struct OuterUses<'r, 'c, 'a> {
    ctx: &'r TransformCtx<'c, 'a>,
    names: FxHashSet<SymbolId>,
}

impl<'a> Visit<'a> for OuterUses<'_, '_, 'a> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ctx.ast
    }

    fn visit_identifier_reference(&mut self, node: IdentifierReference) {
        if let Some(symbol) = self.ctx.reference_symbol(node.node_id()) {
            self.names.insert(symbol);
        }
    }

    fn visit_export_specifier(&mut self, node: ExportSpecifier) {
        if let Some(id) = node.local(self.ctx.ast).as_identifier_name(self.ctx.ast)
            && let Some(symbol) = self.ctx.reference_symbol(id.node_id())
        {
            self.names.insert(symbol);
        }
    }
}
