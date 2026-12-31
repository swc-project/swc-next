//! A direct write can publish its result. A pattern, loop head or postfix
//! update needs a reference instead, so the engine still controls the order
//! of writes, abrupt completions and the value of the enclosing expression.
use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    AssignmentOperator, AstUtf8, AstWtf8, DUMMY_SP, Expr, ExprData, NodeKindData,
    ObjectPropertyKind, PropertyKey, PropertyKind, SimpleAssignmentTarget, Stmt, SubRange,
    SymbolId,
};

use super::System;
use crate::{
    context::TransformCtx,
    module::record::{Export, Value},
};

pub(super) struct Local {
    name: AstUtf8,
    aliases: Vec<AstWtf8>,
    access: bool,
}

#[derive(Default)]
pub(super) struct Bindings<'a> {
    locals: Vec<Local>,
    symbols: FxHashMap<SymbolId, usize>,
    names: FxHashMap<&'a str, usize>,
    object: Option<AstUtf8>,
}

impl<'a> Bindings<'a> {
    pub(super) fn collect(exports: &[Export], ctx: &TransformCtx<'_, 'a>) -> Self {
        let mut bindings = Self::default();
        for export in exports {
            let Value::Local { name, symbol } = export.value else {
                continue;
            };
            let index = *bindings
                .names
                .entry(ctx.ast.get_utf8(name))
                .or_insert_with(|| {
                    let index = bindings.locals.len();
                    bindings.locals.push(Local {
                        name,
                        aliases: Vec::new(),
                        access: false,
                    });
                    index
                });
            if let Some(symbol) = symbol {
                bindings.symbols.insert(symbol, index);
            }
            bindings.locals[index].aliases.push(export.name);
        }
        bindings
    }

    fn reference(
        &mut self,
        index: usize,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> SimpleAssignmentTarget {
        let object = *self
            .object
            .get_or_insert_with(|| ctx.generate_name("_live", 2));
        let local = &mut self.locals[index];
        local.access = true;
        let object = ctx.read(object);
        let key = PropertyKey::IdentifierName(ctx.ast.identifier_name(DUMMY_SP, local.name));
        let target = ctx
            .ast
            .member_expression(DUMMY_SP, object, key, false, false);
        SimpleAssignmentTarget::MemberExpression(target)
    }

    pub(super) fn pattern_target(
        &mut self,
        name: AstUtf8,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> SimpleAssignmentTarget {
        if let Some(&index) = self.names.get(ctx.ast.get_utf8(name)) {
            return self.reference(index, ctx);
        }
        SimpleAssignmentTarget::IdentifierReference(ctx.ast.identifier_reference(DUMMY_SP, name))
    }
}

impl System<'_> {
    pub(in crate::module) fn write_target(
        &mut self,
        node: SimpleAssignmentTarget,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Option<SimpleAssignmentTarget> {
        let reference = node.as_identifier_reference(ctx.ast)?;
        let symbol = ctx.reference_symbol(reference.node_id())?;
        let &index = self.bindings.symbols.get(&symbol)?;
        match ctx.ast.kind_data(ctx.parent()?) {
            NodeKindData::AssignmentExpression(assignment)
                if !matches!(
                    assignment.operator(ctx.ast),
                    AssignmentOperator::LogicalAndAssign
                        | AssignmentOperator::LogicalOrAssign
                        | AssignmentOperator::NullishAssign
                ) =>
            {
                return None;
            }
            NodeKindData::UpdateExpression(update) if update.prefix(ctx.ast) => return None,
            _ => {}
        }
        Some(self.bindings.reference(index, ctx))
    }

    pub(super) fn write(&self, value: Expr, ctx: &mut TransformCtx<'_, '_>) -> Option<Expr> {
        let target = match ctx.ast.expr_data(value) {
            ExprData::AssignmentExpression(assign) => {
                assign.left(ctx.ast).as_simple_assignment_target(ctx.ast)?
            }
            ExprData::UpdateExpression(update) => update.argument(ctx.ast),
            _ => return None,
        };
        let reference = target.as_identifier_reference(ctx.ast)?;
        let symbol = ctx.reference_symbol(reference.node_id())?;
        let &index = self.bindings.symbols.get(&symbol)?;
        let local = &self.bindings.locals[index];
        Some(self.publish(local, value, ctx))
    }

    pub(super) fn initialize(
        &self,
        name: AstUtf8,
        value: Expr,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Expr {
        let target = ctx.read(name);
        let assignment = ctx.assign_to(target, value);
        if let Some(&index) = self.bindings.names.get(ctx.ast.get_utf8(name)) {
            self.publish(&self.bindings.locals[index], assignment, ctx)
        } else {
            assignment
        }
    }

    pub(super) fn publish_one(
        &self,
        name: AstWtf8,
        value: Expr,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Expr {
        let export = ctx.read(self.export);
        let name = ctx.key_string(name);
        ctx.invoke(export, [name, value])
    }

    fn publish(&self, local: &Local, mut value: Expr, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        for &name in local.aliases.iter().rev() {
            value = self.publish_one(name, value, ctx);
        }
        value
    }

    pub(super) fn instantiate(&self, body: &mut Vec<Stmt>, ctx: &mut TransformCtx<'_, '_>) {
        if let Some(table) = self.bindings.object {
            let mut props = Vec::new();
            let parameter = ctx.generate_name("_value", 2);
            for local in &self.bindings.locals {
                if !local.access {
                    continue;
                }
                let read = ctx.read(local.name);
                let ret = ctx.ast.stmt_return_statement(DUMMY_SP, Some(read));
                let get = ctx.factory([], SubRange::empty(), vec![ret]);
                let value = ctx.read(parameter);
                let assign = self.initialize(local.name, value, ctx);
                let assign = ctx.statement(assign);
                let set = ctx.factory([parameter], SubRange::empty(), vec![assign]);
                for (kind, function) in [(PropertyKind::Get, get), (PropertyKind::Set, set)] {
                    let key =
                        PropertyKey::IdentifierName(ctx.ast.identifier_name(DUMMY_SP, local.name));
                    let prop = ctx
                        .ast
                        .object_property(DUMMY_SP, key, function, kind, false, false, false);
                    props.push(ObjectPropertyKind::ObjectProperty(prop));
                }
            }
            let properties = ctx.ast.add_sub_range(props);
            let object = ctx.ast.expr_object_expression(DUMMY_SP, properties);
            body.push(ctx.constant(table, object));
        }
        // Function declarations are already callable when a cycle links.
        // The remaining module bindings have not been initialized yet.
        for local in &self.bindings.locals {
            let value = ctx.read(local.name);
            let call = self.publish(local, value, ctx);
            body.push(ctx.statement(call));
        }
    }
}
