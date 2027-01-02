//! Shared builders for expressions and assignment targets.
use swc_next_ecma_ast::{
    AssignmentExpression, AssignmentOperator, AssignmentTarget, AstWtf8, BinaryOperator, Class,
    ClassType, CloneIn, DUMMY_SP, Expr, ExprData, GetSpan, IdentifierReference, LogicalOperator,
    NodeId, NodeKindData, PropertyKey, SetSpan, SimpleAssignmentTarget, UnaryOperator,
};
use swc_next_ecma_semantic::{ReferenceFlags, scope::ScopeKind};

use super::{BoundIdentifier, HelperKind, TransformCtx};

/// A stable value. Each subsequent use gets a distinct reference in the AST.
#[derive(Clone, Copy)]
pub(crate) enum Value {
    Local(IdentifierReference),
    Literal(Expr),
    Temporary(BoundIdentifier),
}

impl Value {
    pub(crate) fn read(self, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        match self {
            Self::Local(reference) => Expr::IdentifierReference(ctx.copy_read(reference)),
            Self::Literal(value) => ctx.add_node(|ast| value.clone_in(ast)),
            Self::Temporary(binding) => Expr::IdentifierReference(binding.reference_read(
                ctx,
                ctx.current_scope(),
                DUMMY_SP,
            )),
        }
    }
}

pub(crate) enum AssignmentOrder {
    /// Logical assignment reads the property before deciding to assign.
    ReadFirst,
    /// Ordinary assignment evaluates its left-hand reference before the RHS.
    WriteFirst,
}

impl TransformCtx<'_, '_> {
    /// A class expression cannot carry declaration-only modifiers, even
    /// when the caller asked to preserve TypeScript syntax.
    pub(crate) fn convert_class_to_expression(&mut self, class: Class) {
        class.set_class_type(self.ast, ClassType::ClassExpression);
        class.set_abstract(self.ast, false);
    }

    /// Parentheses and type wrappers retain a member reference, including
    /// the receiver needed for a call through that reference.
    pub(crate) fn unwrapped_reference(&self, mut expr: Expr) -> Expr {
        loop {
            expr = match self.ast.expr_data(expr) {
                ExprData::ParenthesizedExpression(node) => node.expression(self.ast),
                ExprData::TsAsExpression(node) => node.expression(self.ast),
                ExprData::TsSatisfiesExpression(node) => node.expression(self.ast),
                ExprData::TsTypeAssertion(node) => node.expression(self.ast),
                ExprData::TsNonNullExpression(node) => node.expression(self.ast),
                ExprData::TsInstantiationExpression(node) => node.expression(self.ast),
                _ => return expr,
            };
        }
    }

    /// The reference's outermost wrapper and the node consuming it.
    pub(crate) fn reference_parent(&self) -> Option<(NodeId, NodeId)> {
        let mut ancestors = self.ancestors();
        let mut child = ancestors.next()?;
        for parent in ancestors {
            match self.ast.kind_data(parent) {
                NodeKindData::ChainExpression(_)
                | NodeKindData::ParenthesizedExpression(_)
                | NodeKindData::TsAsExpression(_)
                | NodeKindData::TsSatisfiesExpression(_)
                | NodeKindData::TsTypeAssertion(_)
                | NodeKindData::TsNonNullExpression(_)
                | NodeKindData::TsInstantiationExpression(_) => child = parent,
                _ => return Some((child, parent)),
            }
        }
        None
    }

    pub(crate) fn is_callee(&self) -> bool {
        let Some((child, parent)) = self.reference_parent() else {
            return false;
        };
        match self.ast.kind_data(parent) {
            NodeKindData::CallExpression(call) => call.callee(self.ast).node_id() == child,
            NodeKindData::TaggedTemplateExpression(tag) => tag.tag(self.ast).node_id() == child,
            _ => false,
        }
    }

    pub(crate) fn undefined(&mut self) -> Expr {
        self.add_node(|ast| {
            let zero = ast.expr_numeric_literal(DUMMY_SP, 0.0, None);
            ast.expr_unary_expression(DUMMY_SP, zero, UnaryOperator::Void)
        })
    }

    /// The string used by ToPropertyKey when no expression needs evaluation.
    pub(crate) fn static_key(&mut self, key: PropertyKey) -> Option<AstWtf8> {
        if let Some(id) = key.as_identifier_name(self.ast) {
            return Some(id.name(self.ast).into());
        }
        let value = key.as_expr(self.ast)?;
        let text = match self.ast.expr_data(value) {
            ExprData::StringLiteral(literal) => return Some(literal.value(self.ast)),
            ExprData::NumericLiteral(number) => {
                return Some(
                    self.ast
                        .add_utf8(zmij_ecma::Buffer::new().format(number.value(self.ast)))
                        .into(),
                );
            }
            ExprData::BigIntLiteral(number) => number.value(self.ast)?.to_str_radix(10),
            ExprData::PrivateIdentifier(id) => format!("#{}", self.ast.get_utf8(id.name(self.ast))),
            _ => return None,
        };
        Some(self.ast.add_utf8(&text).into())
    }

    pub(crate) fn member(&mut self, object: Expr, name: &str) -> Expr {
        self.add_node(|ast| {
            let name = ast.add_utf8(name);
            let key = PropertyKey::IdentifierName(ast.identifier_name(DUMMY_SP, name));
            ast.expr_member_expression(DUMMY_SP, object, key, false, false)
        })
    }

    /// The enclosing source may bind both the built-in and globalThis.
    /// Only the shadowed case needs an external lexical environment.
    pub(crate) fn intrinsic(&mut self, name: &str) -> Expr {
        if !self.is_shadowed(name) {
            return self.unresolved(name);
        }
        let builtins = self.helper_reference(HelperKind::Intrinsics, self.current_scope());
        self.member(builtins, name)
    }

    pub(crate) fn host_global(&mut self, name: &str) -> Expr {
        if !self.is_shadowed(name) {
            return self.unresolved(name);
        }
        let global = self.unresolved("globalThis");
        self.member(global, name)
    }

    fn is_shadowed(&self, name: &str) -> bool {
        let model = self.semantic();
        let mut ancestor = Some(self.current_scope());
        while let Some(id) = ancestor {
            if let Some(symbol) = model.binding(id, name.as_bytes()) {
                let flags = model.symbol_flags(symbol);
                if flags.in_value_space()
                    || flags.contains(swc_next_ecma_semantic::SymbolFlags::IMPORT)
                {
                    return true;
                }
            }
            ancestor = model.scope(id).parent;
        }
        false
    }

    fn unresolved(&mut self, name: &str) -> Expr {
        let name = self.ast.add_utf8(name);
        let ident = self.ast.identifier_reference(DUMMY_SP, name);
        self.register_reference(self.current_scope(), ident, None, ReferenceFlags::default());
        Expr::IdentifierReference(ident)
    }

    fn copy_read(&mut self, original: IdentifierReference) -> IdentifierReference {
        let symbol = self.reference_symbol(original.node_id());
        let reference = original.clone_in(self.ast);
        self.register_reference(
            self.current_scope(),
            reference,
            symbol,
            ReferenceFlags::default(),
        );
        reference
    }

    /// Evaluate an expression once. An intervening getter or computed key can
    /// reassign even a local variable, so only reuse locals for adjacent reads.
    pub(crate) fn capture(
        &mut self,
        expression: Expr,
        base: &str,
        adjacent: bool,
    ) -> (Expr, Value) {
        match self.ast.expr_data(expression) {
            ExprData::ThisExpression(_)
            | ExprData::Super(_)
            | ExprData::NumericLiteral(_)
            | ExprData::StringLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_) => {
                return (expression, Value::Literal(expression));
            }
            ExprData::IdentifierReference(id)
                if adjacent
                    && self
                        .semantic()
                        .reference_of(id.node_id())
                        .and_then(|r| self.semantic().reference(r).symbol)
                        .is_some_and(|s| {
                            !self.state.convert_modules
                                || !self
                                    .semantic()
                                    .symbol_flags(s)
                                    .contains(swc_next_ecma_semantic::SymbolFlags::IMPORT)
                        }) =>
            {
                return (expression, Value::Local(id));
            }
            _ => {}
        }
        let scope = self.current_scope();
        let binding = self.generate_var(scope, base);
        let first = binding.assign(self, scope, DUMMY_SP, expression);
        (first, Value::Temporary(binding))
    }

    /// Split the original assignment into one read and one ordinary write.
    /// The first use evaluates the base and key. Keep the raw key because
    /// each property access may invoke a user-supplied primitive conversion.
    pub(crate) fn split_assignment(
        &mut self,
        assignment: AssignmentExpression,
        order: AssignmentOrder,
    ) -> Option<Expr> {
        let left = assignment
            .left(self.ast)
            .as_simple_assignment_target(self.ast)?;
        let read = if let Some(id) = left.as_identifier_reference(self.ast) {
            Expr::IdentifierReference(self.copy_read(id))
        } else {
            let member = left.as_member_expression(self.ast)?;
            let (first_base, base) = self.capture(member.object(self.ast), "_obj", false);
            let second_base = base.read(self);
            let key = member.property(self.ast);
            let computed = member.computed(self.ast);
            // A private name is represented by an expression key too, but
            // it cannot be evaluated independently of its receiver.
            let (first_key, second_key) = if computed && let Some(key) = key.as_expr(self.ast) {
                let (first, key) = self.capture(key, "_key", false);
                (PropertyKey::Expr(first), PropertyKey::Expr(key.read(self)))
            } else {
                (key, self.add_node(|ast| key.clone_in(ast)))
            };
            member.set_object(self.ast, first_base);
            member.set_property(self.ast, first_key);
            let second = self.add_node(|ast| {
                ast.member_expression(member.span(ast), second_base, second_key, computed, false)
            });
            match order {
                AssignmentOrder::ReadFirst => {
                    let target = AssignmentTarget::SimpleAssignmentTarget(
                        SimpleAssignmentTarget::MemberExpression(second),
                    );
                    assignment.set_left(self.ast, target);
                    Expr::MemberExpression(member)
                }
                AssignmentOrder::WriteFirst => Expr::MemberExpression(second),
            }
        };
        assignment.set_operator(self.ast, AssignmentOperator::Assign);
        Some(read)
    }

    pub(crate) fn null_test(&mut self, value: Expr, op: BinaryOperator) -> (Expr, Value) {
        let (first, value) = self.capture(value, "_ref", true);
        let test = self.add_node(|ast| {
            let null = ast.expr_null_literal(DUMMY_SP);
            ast.expr_binary_expression(DUMMY_SP, first, null, op)
        });
        (test, value)
    }

    /// Build the short-circuit branch of `??` or `?.` plus the value
    /// available on the other branch.
    pub(crate) fn nullish_test(
        &mut self,
        value: Expr,
        no_document_all: bool,
        negate: bool,
    ) -> (Expr, Value) {
        let op = match (negate, no_document_all) {
            (false, false) => BinaryOperator::StrictEqual,
            (true, false) => BinaryOperator::StrictNotEqual,
            (false, true) => BinaryOperator::Equal,
            (true, true) => BinaryOperator::NotEqual,
        };
        let (left, value) = self.null_test(value, op);
        if no_document_all {
            return (left, value);
        }
        let second = value.read(self);
        let undefined = self.undefined();
        let test = self.add_node(|ast| {
            let right = ast.expr_binary_expression(DUMMY_SP, second, undefined, op);
            let logical = if negate {
                LogicalOperator::And
            } else {
                LogicalOperator::Or
            };
            ast.expr_logical_expression(DUMMY_SP, left, right, logical)
        });
        (test, value)
    }

    /// Parameter initializers cannot see body vars. Instance field
    /// initializers also need fresh temporaries on recursive construction.
    pub(crate) fn needs_local_temps(&self) -> bool {
        let scope = self.current_scope();
        let model = self.semantic();
        if model
            .scope_function_body(model.scope_hoist_target(scope))
            .is_some()
        {
            return true;
        }
        // A concise arrow has no FunctionBody node and hence no distinct
        // body scope until we insert its first temporary declaration.
        if let [owner, child, ..] = self.scope_path()
            && let NodeKindData::ArrowFunctionExpression(arrow) = self.ast.kind_data(*owner)
            && arrow.params(self.ast).node_id() == *child
        {
            return true;
        }
        if model.scope(scope).kind != ScopeKind::Class {
            return false;
        }
        let mut child = None;
        for id in self.ancestors() {
            match self.ast.kind_data(id) {
                NodeKindData::PropertyDefinition(property) => {
                    return !property.r#static(self.ast)
                        && property
                            .value(self.ast)
                            .is_some_and(|expr| Some(expr.node_id()) == child);
                }
                NodeKindData::Class(_) => break,
                _ => child = Some(id),
            }
        }
        false
    }

    /// Enter hooks can let the main visitor move the expression's references
    /// and attach any generated declarations as it walks the new arrow.
    pub(crate) fn isolate_expression(&mut self, value: Expr) -> Expr {
        let parent = self.current_scope();
        let arrow = self.arrow([], |ctx, []| {
            ctx.adopt_unvisited_children(parent, ctx.current_scope());
            value
        });
        arrow.set_span(self.ast, value.span(self.ast));
        self.call(arrow, [])
    }

    /// Exit hooks have already visited the children. Keep the original
    /// reference context visible while building the replacement so a chain
    /// used as a callee can still bind its receiver.
    pub(crate) fn with_local_temps(
        &mut self,
        value: Expr,
        build: impl FnOnce(&mut Self) -> Expr,
    ) -> Expr {
        if !self.needs_local_temps() {
            return build(self);
        }
        let parent = self.current_scope();
        let arrow = self.arrow([], |ctx, []| {
            ctx.move_subtree_to_scope(value, parent, ctx.current_scope());
            build(ctx)
        });
        arrow.set_span(self.ast, value.span(self.ast));
        self.inject_statements_to(arrow.node_id());
        self.call(arrow, [])
    }
}
