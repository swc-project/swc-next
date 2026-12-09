//! Restores optional chains, nullish coalescing, and logical assignments.
//!
//! ```js
//! // Before
//! x === null || x === void 0 ? void 0 : x.m();
//! x !== null && x !== void 0 ? x : fallback();
//! x || (x = init());
//!
//! // After (ES2021)
//! x?.m();
//! x ?? fallback();
//! x ||= init();
//! ```

use swc_next_ecma_ast::{
    AssignmentOperator, Ast, BinaryOperator, ConditionalExpression, Expr, ExprData, GetSpan,
    LogicalExpression, LogicalOperator, NodeId, SetSpan, Span, SymbolId,
};

use super::{
    Candidates, Compressor, Constant,
    value::{Value, skip_parentheses},
};

/// The operands kept from a downleveled conditional. Plan before reduction so
/// eliminated reads do not keep temporary bindings alive.
pub(super) enum NullishRewrite {
    Coalesce {
        base: Expr,
        fallback: Expr,
    },
    Chain {
        base: Expr,
        head: Expr,
        body: Expr,
        detached: bool,
    },
}

impl NullishRewrite {
    pub(super) fn plan(
        ast: &Ast<'_>,
        candidates: &Candidates,
        conditional: ConditionalExpression,
        removable_temp: impl Fn(SymbolId) -> bool,
        removed: &mut Vec<NodeId>,
    ) -> Option<Self> {
        let test = skip_parentheses(ast, conditional.test(ast)).as_logical_expression(ast)?;
        let (op, present, absent) = match test.operator(ast) {
            LogicalOperator::Or => (
                BinaryOperator::StrictEqual,
                conditional.alternate(ast),
                conditional.consequent(ast),
            ),
            LogicalOperator::And => (
                BinaryOperator::StrictNotEqual,
                conditional.consequent(ast),
                conditional.alternate(ast),
            ),
            _ => return None,
        };
        // Loose equality also matches document.all.
        let (base, first_null) = strict_test(ast, candidates, test.left(ast), op)?;
        let (second, second_null) = strict_test(ast, candidates, test.right(ast), op)?;
        let binding = match base.as_assignment_expression(ast) {
            Some(assign) if assign.operator(ast) == AssignmentOperator::Assign => {
                Expr::IdentifierReference(
                    assign
                        .left(ast)
                        .as_simple_assignment_target(ast)?
                        .as_identifier_reference(ast)?,
                )
            }
            _ => base,
        };
        let symbol = candidates.stable_bindings.get(&binding.node_id())?;
        let same = |expr| {
            candidates
                .stable_bindings
                .get(&skip_parentheses(ast, expr).node_id())
                == Some(symbol)
        };
        if first_null == second_null || !same(second) {
            return None;
        }
        // A transpiler temporary with only this write and the two reads
        // below can disappear. Keep assignments that name their RHS.
        let value = if let Some(assign) = base.as_assignment_expression(ast)
            && removable_temp(*symbol)
            && !crate::mangle::takes_name(ast, assign.right(ast), true, true)
        {
            assign.right(ast)
        } else {
            base
        };
        let (rewrite, repeated) = if same(present) {
            (
                Self::Coalesce {
                    base: value,
                    fallback: absent,
                },
                present,
            )
        } else {
            if !matches!(constant(ast, candidates, absent), Some(Value::Undefined)) {
                return None;
            }
            let body = skip_parentheses(ast, present);
            let mut head = body;
            loop {
                let object = match ast.expr_data(head) {
                    ExprData::MemberExpression(m) => m.object(ast),
                    ExprData::CallExpression(c) => c.callee(ast),
                    _ => return None,
                };
                if same(object) {
                    break (
                        Self::Chain {
                            base: value,
                            head,
                            body,
                            detached: head.is_call_expression(ast) && value != base,
                        },
                        object,
                    );
                }
                head = object;
            }
        };
        if value != base {
            removed.push(binding.node_id());
        }
        removed.extend([second.node_id(), skip_parentheses(ast, repeated).node_id()]);
        Some(rewrite)
    }

    pub(super) fn apply(self, ast: &mut Ast<'_>, span: Span) -> Expr {
        match self {
            Self::Coalesce { base, fallback } => ast.expr_logical_expression(
                span,
                base,
                fallback,
                LogicalOperator::NullishCoalescing,
            ),
            Self::Chain {
                base,
                head,
                body,
                detached,
            } => {
                match ast.expr_data(head) {
                    ExprData::MemberExpression(member) => {
                        member.set_object(ast, base);
                        member.set_optional(ast, true);
                    }
                    ExprData::CallExpression(call) => {
                        // A function read into a temporary is called without a receiver.
                        let callee = if detached {
                            let zero = super::number(ast, span, 0.0);
                            super::statements::sequence(ast, &[zero, base])
                        } else {
                            base
                        };
                        call.set_callee(ast, callee);
                        call.set_optional(ast, true);
                    }
                    _ => unreachable!(),
                }
                ast.expr_chain_expression(span, body)
            }
        }
    }
}

/// Returns the checked operand and whether it was compared to null.
fn strict_test(
    ast: &Ast<'_>,
    candidates: &Candidates,
    expr: Expr,
    op: BinaryOperator,
) -> Option<(Expr, bool)> {
    let binary = skip_parentheses(ast, expr).as_binary_expression(ast)?;
    if binary.operator(ast) != op {
        return None;
    }
    let left = skip_parentheses(ast, binary.left(ast));
    let right = skip_parentheses(ast, binary.right(ast));
    for (literal, checked) in [(right, left), (left, right)] {
        match constant(ast, candidates, literal) {
            Some(Value::Null) => return Some((checked, true)),
            Some(Value::Undefined) => return Some((checked, false)),
            _ => {}
        }
    }
    None
}

fn constant<'a>(ast: &Ast<'a>, candidates: &Candidates, expr: Expr) -> Option<Value<'a>> {
    let expr = skip_parentheses(ast, expr);
    match candidates.globals.get(&expr.node_id()) {
        Some(Constant::Undefined) => Some(Value::Undefined),
        Some(Constant::Null) => Some(Value::Null),
        _ => Value::of(ast, expr),
    }
}

impl Compressor {
    pub(super) fn shorten_guard(&self, ast: &mut Ast<'_>, expr: Expr) -> Expr {
        expr.as_logical_expression(ast)
            .and_then(|logical| self.logical_assignment(ast, logical))
            .unwrap_or(expr)
    }

    pub(super) fn logical_assignment(
        &self,
        ast: &mut Ast<'_>,
        logical: LogicalExpression,
    ) -> Option<Expr> {
        if !self.options.conditionals || self.options.target < 2021 {
            return None;
        }
        let assign = skip_parentheses(ast, logical.right(ast)).as_assignment_expression(ast)?;
        if assign.operator(ast) != AssignmentOperator::Assign {
            return None;
        }
        let target = assign
            .left(ast)
            .as_simple_assignment_target(ast)?
            .as_identifier_reference(ast)?;
        let bindings = &self.candidates.stable_bindings;
        let symbol = bindings.get(&target.node_id())?;
        if bindings.get(&skip_parentheses(ast, logical.left(ast)).node_id()) != Some(symbol) {
            return None;
        }
        let op = match logical.operator(ast) {
            LogicalOperator::And => AssignmentOperator::LogicalAndAssign,
            LogicalOperator::Or => AssignmentOperator::LogicalOrAssign,
            LogicalOperator::NullishCoalescing => AssignmentOperator::NullishAssign,
        };
        assign.set_operator(ast, op);
        assign.set_span(ast, logical.span(ast));
        Some(Expr::AssignmentExpression(assign))
    }
}
