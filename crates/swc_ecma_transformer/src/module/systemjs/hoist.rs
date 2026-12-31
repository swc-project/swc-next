//! The registration function owns module bindings. Keep the initializer
//! expressions in execute, including var declarations inside blocks and loops.
use super::System;
use crate::context::TransformCtx;
use rustc_hash::FxHashSet;
use swc_next_ecma_ast::{
    AssignmentOperator, AssignmentTarget, Ast, BindingPattern, BindingPatternData, BindingProperty,
    DUMMY_SP, Decl, Expr, ForStatement, ForStatementInit, ForStatementLeft, GetSpan, Stmt,
    VariableDeclaration, VariableKind, VisitMut, VisitMutWith,
};

impl System<'_> {
    pub(in crate::module) fn variable_statement(
        &mut self,
        node: Stmt,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Option<Stmt> {
        let decl = node
            .as_declaration(ctx.ast)?
            .as_variable_declaration(ctx.ast)?;
        let top = ctx.parent() == Some(ctx.ast.root_program().node_id());
        if !top && (decl.kind(ctx.ast) != VariableKind::Var || !ctx.in_module_scope()) {
            return None;
        }
        let span = node.span(ctx.ast);
        let stmt = match self.initializers(decl, ctx) {
            Some(value) => ctx.ast.stmt_expression_statement(span, value),
            None => ctx.ast.stmt_empty_statement(span),
        };
        Some(ctx.inherits_comments(stmt, node))
    }

    pub(in crate::module) fn for_init(
        &mut self,
        node: ForStatement,
        ctx: &mut TransformCtx<'_, '_>,
    ) {
        if let Some(var) = node
            .init(ctx.ast)
            .and_then(|i| i.as_variable_declaration(ctx.ast))
            && var.kind(ctx.ast) == VariableKind::Var
            && ctx.in_module_scope()
        {
            let init = self.initializers(var, ctx).map(ForStatementInit::Expr);
            node.set_init(ctx.ast, init);
        }
    }

    pub(in crate::module) fn for_left(
        &mut self,
        left: ForStatementLeft,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Option<ForStatementLeft> {
        let var = left.as_variable_declaration(ctx.ast)?;
        if var.kind(ctx.ast) != VariableKind::Var || !ctx.in_module_scope() {
            return None;
        }
        let slot = var.declarators(ctx.ast).iter().next()?;
        let pattern = ctx.ast.get_node_in_sub_range(slot).id(ctx.ast);
        let target = self.pattern(pattern, ctx);
        Some(ForStatementLeft::AssignmentTarget(target))
    }

    fn initializers(
        &mut self,
        node: VariableDeclaration,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Option<Expr> {
        let mut values = Vec::new();
        for slot in node.declarators(ctx.ast).iter() {
            let decl = ctx.ast.get_node_in_sub_range(slot);
            let pattern = decl.id(ctx.ast);
            if let Some(binding) = pattern.as_binding_identifier(ctx.ast) {
                let name = binding.name(ctx.ast);
                self.vars.push(name);
                if let Some(init) = decl.init(ctx.ast) {
                    values.push(self.initialize(name, init, ctx));
                }
            } else {
                let target = self.pattern(pattern, ctx);
                if let Some(init) = decl.init(ctx.ast) {
                    values.push(ctx.ast.expr_assignment_expression(
                        decl.span(ctx.ast),
                        target,
                        init,
                        AssignmentOperator::Assign,
                    ));
                }
            }
        }
        match values.as_slice() {
            [] => None,
            [expr] => Some(*expr),
            _ => {
                let items = ctx.ast.add_sub_range(values);
                Some(ctx.ast.expr_sequence_expression(node.span(ctx.ast), items))
            }
        }
    }

    fn pattern(
        &mut self,
        pattern: BindingPattern,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> AssignmentTarget {
        let target = pattern
            .visit_mut_with(&mut Pattern { system: self, ctx })
            .unwrap_or(pattern);
        match ctx.ast.binding_pattern_data(target) {
            BindingPatternData::SimpleAssignmentTarget(target) => {
                AssignmentTarget::SimpleAssignmentTarget(target)
            }
            BindingPatternData::ObjectPattern(object) => {
                AssignmentTarget::ObjectAssignmentTarget(object)
            }
            BindingPatternData::ArrayPattern(array) => {
                AssignmentTarget::ArrayAssignmentTarget(array)
            }
            _ => unreachable!("declarator or loop head"),
        }
    }

    pub(super) fn declarations(&self, body: &mut Vec<Stmt>, ctx: &mut TransformCtx<'_, '_>) {
        if self.vars.is_empty() {
            return;
        }
        let mut declared = FxHashSet::default();
        let declarations = self
            .vars
            .iter()
            .filter_map(|&name| {
                if !declared.insert(ctx.ast.get_utf8(name)) {
                    return None;
                }
                let id = ctx.ast.binding_identifier(DUMMY_SP, name);
                Some(ctx.ast.variable_declarator(
                    DUMMY_SP,
                    BindingPattern::BindingIdentifier(id),
                    None,
                    None,
                    false,
                ))
            })
            .collect::<Vec<_>>();
        let declarations = ctx.ast.add_sub_range(declarations);
        let var = ctx
            .ast
            .variable_declaration(DUMMY_SP, VariableKind::Var, declarations, false);
        body.push(Stmt::Declaration(Decl::VariableDeclaration(var)));
    }
}

struct Pattern<'s, 'c, 'a, 'm> {
    system: &'s mut System<'m>,
    ctx: &'s mut TransformCtx<'c, 'a>,
}

impl<'a> VisitMut<'a> for Pattern<'_, '_, 'a, '_> {
    const VISIT_TS_TYPES: bool = false;
    fn ast(&mut self) -> &mut Ast<'a> {
        self.ctx.ast
    }

    // The shared rewriter already handled computed keys and defaults.
    fn visit_mut_expr(&mut self, _: Expr) -> Option<Expr> {
        None
    }

    fn visit_mut_binding_pattern(&mut self, pattern: BindingPattern) -> Option<BindingPattern> {
        if let Some(id) = pattern.as_binding_identifier(self.ctx.ast) {
            let name = id.name(self.ctx.ast);
            self.system.vars.push(name);
            let target = self.system.bindings.pattern_target(name, self.ctx);
            return Some(BindingPattern::SimpleAssignmentTarget(target));
        }
        pattern.visit_mut_children_with(self)
    }

    fn visit_mut_binding_property(&mut self, property: BindingProperty) -> Option<BindingProperty> {
        property.visit_mut_children_with(self);
        let pattern = property.value(self.ctx.ast);
        let target = pattern
            .as_assignment_pattern(self.ctx.ast)
            .map_or(pattern, |a| a.left(self.ctx.ast));
        if target
            .as_simple_assignment_target(self.ctx.ast)
            .is_some_and(|t| t.is_member_expression(self.ctx.ast))
        {
            property.set_shorthand(self.ctx.ast, false);
        }
        None
    }
}
