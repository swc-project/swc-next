//! `cargo run --example polyfill_usage`
//!
//! ```js
#![doc = include_str!("../../../examples/polyfill_usage/input.js")]
//! ```

use std::collections::BTreeSet;

use swc_next_ecma_ast::{
    Ast, BinaryOperator, Expr, ExprData, IdentifierReference, MemberExpression, NodeId,
    NodeKindData, PropertyKey, PropertyKeyData,
};
use swc_next_ecma_semantic::SymbolFlags;

use super::{
    lookup,
    options::{Id, module_id},
    tables,
};
use crate::context::TransformCtx;

#[derive(Default)]
pub(crate) struct Usage {
    pub(super) modules: BTreeSet<Id>,
    iterators: bool,
    promises: bool,
}

impl Usage {
    fn iterators(&mut self) {
        if !self.iterators {
            self.iterators = true;
            self.modules.extend(
                [
                    "es.array.iterator",
                    "web.dom-collections.iterator",
                    "es.string.iterator",
                ]
                .into_iter()
                .filter_map(module_id),
            );
        }
    }

    fn promises(&mut self) {
        if !self.promises {
            self.promises = true;
            self.builtin("Promise");
        }
    }

    fn builtin(&mut self, name: &str) {
        if let Some(ids) = lookup(tables::GLOBALS, name) {
            self.modules.extend(ids);
        }
    }

    fn property(&mut self, obj: Option<&str>, name: &str) {
        if let Some(obj) = obj {
            if global_object(obj) {
                self.builtin(name);
                return;
            }
            if let Ok(index) = tables::STATIC.binary_search_by_key(&(obj, name), |key| key.0) {
                let list = tables::STATIC[index].1;
                self.modules.extend(tables::LISTS[usize::from(list)]);
                return;
            }
        }
        if let Some(ids) = lookup(tables::INSTANCE, name) {
            self.modules.extend(ids);
        }
    }

    /// Observe syntax before lowering can replace a function or loop.
    pub(crate) fn enter_node(&mut self, node: NodeId, ctx: &TransformCtx<'_, '_>) {
        let ast = &*ctx.ast;
        match ast.kind_data(node) {
            NodeKindData::Function(f) if f.r#async(ast) => self.promises(),
            NodeKindData::ArrowFunctionExpression(f) if f.r#async(ast) => self.promises(),
            NodeKindData::ForOfStatement(stmt) => {
                self.iterators();
                if stmt.r#await(ast) {
                    self.promises();
                }
            }
            NodeKindData::ArrayPattern(_) => self.iterators(),
            NodeKindData::SpreadElement(_)
                if matches!(
                    ctx.parent().map(|id| ast.kind_data(id)),
                    Some(
                        NodeKindData::ArrayExpression(_)
                            | NodeKindData::CallExpression(_)
                            | NodeKindData::NewExpression(_)
                    )
                ) =>
            {
                self.iterators()
            }
            NodeKindData::ObjectPattern(pattern)
                if !matches!(
                    ctx.parent().map(|id| ast.kind_data(id)),
                    Some(
                        NodeKindData::VariableDeclarator(_) | NodeKindData::AssignmentExpression(_)
                    )
                ) =>
            {
                self.pattern(pattern, None, ctx);
            }
            _ => {}
        }
    }

    // The initializer is visited after the pattern. Resolve static properties
    // from the final right-hand side, including any global substitutions.
    pub(crate) fn variable(
        &mut self,
        var: swc_next_ecma_ast::VariableDeclarator,
        ctx: &TransformCtx<'_, '_>,
    ) {
        if let Some(pattern) = var.id(ctx.ast).as_object_pattern(ctx.ast) {
            self.pattern(pattern, var.init(ctx.ast), ctx);
        }
    }

    fn pattern(
        &mut self,
        pattern: swc_next_ecma_ast::ObjectPattern,
        source: Option<Expr>,
        ctx: &TransformCtx<'_, '_>,
    ) {
        let ast = &*ctx.ast;
        let obj = source.and_then(|expr| object_name(expr, ctx));
        for slot in pattern.properties(ast).iter() {
            let prop = ast.get_node_in_sub_range(slot);
            if let Some(name) = property_name(prop.key(ast), ast) {
                self.property(obj, name);
            }
        }
    }

    pub(crate) fn member(&mut self, member: MemberExpression, ctx: &TransformCtx<'_, '_>) {
        let ast = &*ctx.ast;
        let obj = member.object(ast);
        if !obj.is_super(ast)
            && let Some(name) = property_name(member.property(ast), ast)
        {
            self.property(object_name(obj, ctx), name);
        }
    }

    /// Read the surviving expression, after type erasure and substitutions.
    pub(crate) fn exit_expr(&mut self, expr: Expr, ctx: &TransformCtx<'_, '_>) {
        let ast = &*ctx.ast;
        match ast.expr_data(expr) {
            ExprData::IdentifierReference(id) if is_global(id, ctx) => {
                self.builtin(ast.get_utf8(id.name(ast)));
            }
            ExprData::AssignmentExpression(assign) => {
                if let Some(pattern) = assign.left(ast).as_object_assignment_target(ast) {
                    self.pattern(pattern, Some(assign.right(ast)), ctx);
                }
            }
            ExprData::BinaryExpression(binary) if binary.operator(ast) == BinaryOperator::In => {
                if let Some(key) = binary.left(ast).as_string_literal(ast)
                    && let Some(name) = ast.get_wtf8(key.value(ast)).as_str()
                {
                    self.property(object_name(binary.right(ast), ctx), name);
                }
            }
            ExprData::ImportExpression(import) if !import.sync(ast) => self.promises(),
            ExprData::YieldExpression(expr) if expr.delegate(ast) => self.iterators(),
            _ => {}
        }
    }
}

fn is_global(id: IdentifierReference, ctx: &TransformCtx<'_, '_>) -> bool {
    ctx.reference_symbol(id.node_id()).is_none_or(|symbol| {
        ctx.semantic()
            .symbol_flags(symbol)
            .contains(SymbolFlags::AMBIENT)
    })
}

fn global_object(name: &str) -> bool {
    matches!(name, "global" | "globalThis" | "self" | "window")
}

fn object_name<'a>(mut obj: Expr, ctx: &TransformCtx<'_, 'a>) -> Option<&'a str> {
    let ast = &*ctx.ast;
    while let Some(wrapper) = obj.as_parenthesized_expression(ast) {
        obj = wrapper.expression(ast);
    }
    if let Some(id) = obj.as_identifier_reference(ast) {
        return is_global(id, ctx).then(|| ast.get_utf8(id.name(ast)));
    }
    let member = obj.as_member_expression(ast)?;
    let root = member.object(ast).as_identifier_reference(ast)?;
    if is_global(root, ctx) && global_object(ast.get_utf8(root.name(ast))) {
        return property_name(member.property(ast), ast);
    }
    None
}

fn property_name<'a>(key: PropertyKey, ast: &Ast<'a>) -> Option<&'a str> {
    match ast.property_key_data(key) {
        PropertyKeyData::IdentifierName(id) => Some(ast.get_utf8(id.name(ast))),
        PropertyKeyData::Expr(expr) => ast
            .get_wtf8(expr.as_string_literal(ast)?.value(ast))
            .as_str(),
    }
}
