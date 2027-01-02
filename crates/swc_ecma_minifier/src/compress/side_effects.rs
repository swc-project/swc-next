//! Strips unused side-effect-free expressions and `/* #__PURE__ */` calls
//! (`side_effects`), and with `pristine_globals`, empty `Map`, `Set`,
//! `WeakMap`, and `WeakSet` constructions and `Object.keys` calls on object
//! and array literals.
//!
//! Keeps only observable sub-expressions in statement expressions, `void`
//! operands, `for` headers, and non-final sequence items.
//!
//! ```js
//! // Before
//! 1;
//! (a, b());
//! /* #__PURE__ */ wrap(effect());
//! new Map();
//! Object.keys({ a: 1 }).length;
//!
//! // After
//! b();
//! effect();
//! ```

use swc_next_ecma_ast::{
    ArgumentData, Ast, BinaryOperator, Class, Expr, ExprData, ForStatementInit,
    ForStatementInitData, GetSpan, LogicalExpression, LogicalOperator, NodeKindData,
    ObjectPropertyKindData, PropertyKeyData, PropertyKind, Span, Stmt, UnaryExpression,
    UnaryOperator,
};

use super::{
    Compressor, booleans, dead_code, effects, number, statements,
    value::{self, Value, has_spread},
};
use crate::CompressOptions;

impl Compressor {
    /// Builds `left operator right` whose value is unused. With `booleans`,
    /// the operator is switched when negating `left` prints shorter; see
    /// `booleans::flip_unused_logical`.
    fn unused_logical(
        &self,
        ast: &mut Ast<'_>,
        span: Span,
        left: Expr,
        right: Expr,
        operator: LogicalOperator,
    ) -> Expr {
        if self.options.booleans && operator != LogicalOperator::NullishCoalescing {
            return booleans::guard(ast, span, left, right, operator == LogicalOperator::And);
        }
        Expr::LogicalExpression(ast.logical_expression(span, left, right, operator))
    }

    /// O(1) fast path for expressions whose dropped form is known without
    /// touching the `effects` buffer.
    #[inline(always)]
    fn drop_value_fast(&self, ast: &Ast<'_>, expr: Expr) -> Option<Option<Expr>> {
        match ast.expr_data(expr) {
            ExprData::MemberExpression(_) | ExprData::CallExpression(_)
                if self.listed_literal(ast, expr).is_some() =>
            {
                None
            }
            ExprData::AssignmentExpression(_)
            | ExprData::UpdateExpression(_)
            | ExprData::AwaitExpression(_)
            | ExprData::YieldExpression(_)
            | ExprData::MemberExpression(_)
            | ExprData::ChainExpression(_)
            | ExprData::ThisExpression(_)
            | ExprData::Super(_)
            | ExprData::ImportExpression(_) => Some(Some(expr)),
            ExprData::TaggedTemplateExpression(tagged) if !tagged.pure(ast) => Some(Some(expr)),
            ExprData::CallExpression(_)
                if effects::pure_arguments(ast, expr).is_none()
                    && !self.candidates.pure_calls.contains(expr.node_id()) =>
            {
                Some(Some(expr))
            }
            ExprData::NewExpression(new) if self.creates_empty_collection(ast, new) => Some(None),
            ExprData::NewExpression(_) if effects::pure_arguments(ast, expr).is_none() => {
                Some(Some(expr))
            }
            ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::RegExpLiteral(_)
            | ExprData::MetaProperty(_)
            | ExprData::Function(_)
            | ExprData::ArrowFunctionExpression(_) => Some(None),
            ExprData::IdentifierReference(_) => {
                Some((!self.candidates.flags.is_pure_read(expr.node_id())).then_some(expr))
            }
            _ => None,
        }
    }

    /// Returns an expression with the side effects of `expr`, for a position
    /// whose value is unused, or `None` when nothing observable remains.
    /// Returns `expr` itself when nothing can be removed.
    pub(super) fn drop_value(&self, ast: &mut Ast<'_>, expr: Expr) -> Option<Expr> {
        self.drop_compressed_value::<false>(ast, expr)
    }

    /// Like `drop_value`. With `UNUSED`, `expr` was already compressed as an
    /// expression whose value is unused.
    fn drop_compressed_value<const UNUSED: bool>(
        &self,
        ast: &mut Ast<'_>,
        expr: Expr,
    ) -> Option<Expr> {
        if let Some(fast) = self.drop_value_fast(ast, expr) {
            return fast;
        }
        let mut effects = self.effects.take();
        let kept = match ast.expr_data(expr) {
            ExprData::LogicalExpression(logical) if UNUSED => {
                self.collect_logical_effects(ast, expr, logical, false, &mut effects);
                (!effects.is_empty()).then(|| statements::sequence(ast, &effects))
            }
            _ => self.drop_value_slow(ast, expr, &mut effects),
        };
        effects.clear();
        self.effects.set(effects);
        kept
    }

    /// Like `drop_value`, reusing the caller's `effects` buffer as a scratch
    /// stack so nested calls never allocate a new `Vec`.
    fn drop_value_in(
        &self,
        ast: &mut Ast<'_>,
        expr: Expr,
        effects: &mut Vec<Expr>,
    ) -> Option<Expr> {
        if let Some(fast) = self.drop_value_fast(ast, expr) {
            return fast;
        }
        self.drop_value_slow(ast, expr, effects)
    }

    fn drop_value_slow(
        &self,
        ast: &mut Ast<'_>,
        expr: Expr,
        effects: &mut Vec<Expr>,
    ) -> Option<Expr> {
        let start = effects.len();
        self.collect_effects(ast, expr, effects);
        let slice = &effects[start..];
        let kept = if let ExprData::SequenceExpression(sequence) = ast.expr_data(expr)
            && slice.iter().copied().eq(sequence
                .expressions(ast)
                .iter()
                .map(|id| ast.get_node_in_sub_range(id)))
        {
            Some(expr)
        } else {
            (!slice.is_empty()).then(|| statements::sequence(ast, slice))
        };
        effects.truncate(start);
        kept
    }

    /// Removes the unused values of an expression statement or of a `for`
    /// initializer and update, and rewrites called function expressions.
    /// Returns the statement that replaces an expression statement with
    /// nothing to evaluate.
    pub(super) fn drop_statement_values(&self, ast: &mut Ast<'_>, node: Stmt) -> Option<Stmt> {
        self.drop_compressed_statement_values::<false>(ast, node)
    }

    /// Like `drop_statement_values`. With `UNUSED`, the expression of an
    /// expression statement was already compressed as an unused one.
    pub(super) fn drop_compressed_statement_values<const UNUSED: bool>(
        &self,
        ast: &mut Ast<'_>,
        node: Stmt,
    ) -> Option<Stmt> {
        match ast.kind_data(node.node_id()) {
            NodeKindData::ExpressionStatement(statement) => {
                let expression = statement.expression(ast);
                let kept = if self.options.side_effects {
                    self.drop_compressed_value::<UNUSED>(ast, expression)
                } else {
                    Some(expression)
                };
                let Some(kept) = kept else {
                    return Some(ast.stmt_empty_statement(node.span(ast)));
                };
                let kept = statement_iifes(ast, &self.options, kept);
                if kept != expression {
                    statement.set_expression(ast, kept);
                }
            }
            NodeKindData::ForStatement(statement) if self.options.side_effects => {
                if let Some(init) = statement.init(ast)
                    && let ForStatementInitData::Expr(init) = ast.for_statement_init_data(init)
                {
                    let kept = self.drop_value(ast, init);
                    if kept != Some(init) {
                        statement.set_init(ast, kept.map(ForStatementInit::Expr));
                    }
                }
                if let Some(update) = statement.update(ast) {
                    let kept = self.drop_value(ast, update);
                    if kept != Some(update) {
                        statement.set_update(ast, kept);
                    }
                }
            }
            _ => {}
        }
        None
    }

    /// Removes the side-effect-free parts of a `void` operand, and replaces
    /// an operand with nothing to evaluate with `0`, so the result prints as
    /// the canonical `void 0`.
    pub(super) fn drop_void_operand(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        unary: UnaryExpression,
    ) -> Option<Expr> {
        let argument = unary.argument(ast);
        let kept = match self.drop_value(ast, argument) {
            Some(kept) if kept == argument => return None,
            Some(kept) => kept,
            None if matches!(ast.expr_data(argument), ExprData::NumericLiteral(literal)
                if literal.value(ast) == 0.0) =>
            {
                return None;
            }
            None => number(ast, argument.span(ast), 0.0),
        };
        let span = node.span(ast);
        Some(Expr::UnaryExpression(ast.unary_expression(
            span,
            kept,
            UnaryOperator::Void,
        )))
    }

    /// Removes the unused items of a sequence whose value is used. Returns
    /// `None` when every item is kept.
    ///
    /// A sequence in a reference position keeps a leading `0` before a kept
    /// reference, so `(0, a.b)()` still calls `a.b` without a receiver.
    pub(super) fn trim_sequence(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        reference_position: bool,
    ) -> Option<Expr> {
        let ExprData::SequenceExpression(sequence) = ast.expr_data(node) else {
            return None;
        };
        let exprs = sequence.expressions(ast);
        let unused_len = exprs.len().checked_sub(1)?;
        let last = exprs.get_node(ast, unused_len)?;
        let mut kept = self.effects.take();
        for id in exprs.iter().take(unused_len) {
            let item = ast.get_node_in_sub_range(id);
            self.collect_effects(ast, item, &mut kept);
        }
        let result = if kept.len() == unused_len
            && kept.iter().copied().eq(exprs
                .iter()
                .take(unused_len)
                .map(|id| ast.get_node_in_sub_range(id)))
        {
            None
        } else if reference_position && kept.is_empty() && dead_code::is_reference(ast, last) {
            if unused_len == 1
                && exprs.get_node(ast, 0).is_some_and(|first| {
                    matches!(ast.expr_data(first), ExprData::NumericLiteral(_))
                })
            {
                None
            } else {
                kept.push(number(ast, node.span(ast), 0.0));
                kept.push(last);
                Some(statements::sequence(ast, &kept))
            }
        } else {
            kept.push(last);
            Some(statements::sequence(ast, &kept))
        };
        kept.clear();
        self.effects.set(kept);
        result
    }

    fn keeps_discarded_class(&self, ast: &Ast<'_>, class: Class) -> bool {
        effects::class_members(ast, class, &|expr| {
            effects::may_have_side_effects(ast, expr)
        }) || self.candidates.kept_classes.contains(class.node_id())
    }

    /// Whether extracting `value` out of an object property whose value is
    /// discarded would still emit `value` without its property naming context
    /// while `keep_fn_names` or `keep_class_names` preserves that name.
    pub(super) fn keeps_discarded_named_value(&self, ast: &Ast<'_>, value: Expr) -> bool {
        if !crate::mangle::takes_name(
            ast,
            value,
            self.options.keep_fn_names,
            self.options.keep_class_names,
        ) {
            return false;
        }
        if !self.options.side_effects {
            return true;
        }
        match ast.expr_data(value::skip_parentheses(ast, value)) {
            ExprData::Class(class) => self.keeps_discarded_class(ast, class),
            _ => false,
        }
    }

    /// `collect_effects` for a logical expression. `flip` tells whether to
    /// rewrite it as `booleans` rewrites an unused one.
    fn collect_logical_effects(
        &self,
        ast: &mut Ast<'_>,
        expr: Expr,
        logical: LogicalExpression,
        flip: bool,
        effects: &mut Vec<Expr>,
    ) {
        let left = logical.left(ast);
        let right = logical.right(ast);
        match self.drop_value_in(ast, right, effects) {
            None => self.collect_effects(ast, left, effects),
            Some(kept) if kept == right => {
                // The value can be unused only since a constant around it was
                // dropped, as in `!a() && b() && false`, so it was not
                // compressed as `a() || b()` before.
                let flipped = if flip {
                    booleans::flip_unused_logical(ast, expr, logical)
                } else {
                    None
                };
                effects.push(flipped.unwrap_or(expr));
            }
            Some(kept) => {
                let span = expr.span(ast);
                let operator = logical.operator(ast);
                effects.push(self.unused_logical(ast, span, left, kept, operator));
            }
        }
    }

    /// Appends the parts of `expr` that may be observable to `effects`, in
    /// evaluation order.
    pub(super) fn collect_effects(&self, ast: &mut Ast<'_>, expr: Expr, effects: &mut Vec<Expr>) {
        match ast.expr_data(expr) {
            ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::RegExpLiteral(_)
            | ExprData::MetaProperty(_)
            | ExprData::Function(_)
            | ExprData::ArrowFunctionExpression(_) => {}
            ExprData::IdentifierReference(_) => {
                if !self.candidates.flags.is_pure_read(expr.node_id()) {
                    effects.push(expr);
                }
            }
            ExprData::ParenthesizedExpression(parenthesized) => {
                self.collect_effects(ast, parenthesized.expression(ast), effects);
            }
            // Methods and instance fields do not run when the class is
            // created; see `effects::class_members`. The heritage and the
            // computed keys can keep the class; see `reduce::keeps_class`.
            ExprData::Class(class) if !self.keeps_discarded_class(ast, class) => {
                if let Some(heritage) = class.super_class(ast) {
                    self.collect_effects(ast, heritage, effects);
                }
                let keys: Vec<_> = effects::computed_keys(ast, class).collect();
                for key in keys {
                    self.collect_effects(ast, key, effects);
                }
            }
            ExprData::SequenceExpression(sequence) => {
                for id in sequence.expressions(ast).iter() {
                    let item = ast.get_node_in_sub_range(id);
                    self.collect_effects(ast, item, effects);
                }
            }
            ExprData::UnaryExpression(unary) => {
                let argument = unary.argument(ast);
                match unary.operator(ast) {
                    // Statements choose this form; see `iife_forms`.
                    UnaryOperator::LogicalNot if is_iife(ast, argument) => effects.push(expr),
                    UnaryOperator::Void | UnaryOperator::LogicalNot => {
                        self.collect_effects(ast, argument, effects);
                    }
                    // A read that is not pure keeps its `typeof`: an
                    // undeclared name can be a global accessor, and the read
                    // alone would throw.
                    UnaryOperator::Typeof
                        if matches!(
                            ast.expr_data(value::skip_parentheses(ast, argument)),
                            ExprData::IdentifierReference(_)
                        ) =>
                    {
                        let id = value::skip_parentheses(ast, argument).node_id();
                        if !self.candidates.flags.is_pure_read(id) {
                            effects.push(expr);
                        }
                    }
                    UnaryOperator::Typeof => self.collect_effects(ast, argument, effects),
                    // The unused-binding analysis also discards constant BigInt
                    // negation and complement. Unary plus on a BigInt throws.
                    UnaryOperator::Negate | UnaryOperator::BitwiseNot
                        if matches!(
                            ast.expr_data(value::skip_parentheses(ast, argument)),
                            ExprData::BigIntLiteral(_)
                        ) => {}
                    // Numeric conversion of a primitive other than a BigInt
                    // or a symbol cannot call user code or throw.
                    UnaryOperator::Negate | UnaryOperator::Positive | UnaryOperator::BitwiseNot
                        if is_primitive(ast, argument) =>
                    {
                        self.collect_effects(ast, argument, effects);
                    }
                    _ => effects.push(expr),
                }
            }
            // Strict equality converts no operand, as `effects` assumes.
            ExprData::BinaryExpression(binary)
                if matches!(
                    binary.operator(ast),
                    BinaryOperator::StrictEqual | BinaryOperator::StrictNotEqual
                ) || !matches!(
                    binary.operator(ast),
                    BinaryOperator::In | BinaryOperator::Instanceof
                ) && is_primitive(ast, binary.left(ast))
                    && is_primitive(ast, binary.right(ast)) =>
            {
                self.collect_effects(ast, binary.left(ast), effects);
                self.collect_effects(ast, binary.right(ast), effects);
            }
            ExprData::LogicalExpression(logical) => {
                self.collect_logical_effects(ast, expr, logical, self.options.booleans, effects);
            }
            ExprData::ConditionalExpression(conditional) => {
                let test = conditional.test(ast);
                let consequent = conditional.consequent(ast);
                let alternate = conditional.alternate(ast);
                let span = expr.span(ast);
                let dropped_consequent = self.drop_value_in(ast, consequent, effects);
                let dropped_alternate = self.drop_value_in(ast, alternate, effects);
                match (dropped_consequent, dropped_alternate) {
                    (None, None) => self.collect_effects(ast, test, effects),
                    (Some(kept), None) => {
                        effects.push(self.unused_logical(
                            ast,
                            span,
                            test,
                            kept,
                            LogicalOperator::And,
                        ));
                    }
                    (None, Some(kept)) => {
                        effects.push(self.unused_logical(
                            ast,
                            span,
                            test,
                            kept,
                            LogicalOperator::Or,
                        ));
                    }
                    (Some(left), Some(right)) if left == consequent && right == alternate => {
                        effects.push(expr);
                    }
                    (Some(left), Some(right)) => effects.push(Expr::ConditionalExpression(
                        ast.conditional_expression(span, test, left, right),
                    )),
                }
            }
            ExprData::ArrayExpression(array) => {
                let elements = array.elements(ast);
                if elements.iter().any(|id| {
                    ast.get_node_in_sub_range(id).is_some_and(|element| {
                        // Spread runs the iterator protocol.
                        matches!(ast.argument_data(element), ArgumentData::SpreadElement(_))
                    })
                }) {
                    effects.push(expr);
                    return;
                }
                for id in elements.iter() {
                    let Some(element) = ast.get_node_in_sub_range(id) else {
                        continue;
                    };
                    let ArgumentData::Expr(element) = ast.argument_data(element) else {
                        unreachable!();
                    };
                    self.collect_effects(ast, element, effects);
                }
            }
            ExprData::ObjectExpression(object) => {
                let properties = object.properties(ast);
                for id in properties.iter() {
                    let property =
                        match ast.object_property_kind_data(ast.get_node_in_sub_range(id)) {
                            ObjectPropertyKindData::ObjectProperty(property) => property,
                            // Spread runs getters.
                            ObjectPropertyKindData::SpreadElement(_) => {
                                effects.push(expr);
                                return;
                            }
                        };
                    let value = property.value(ast);
                    if property.kind(ast) == PropertyKind::Init
                        && !property.method(ast)
                        && self.keeps_discarded_named_value(ast, value)
                    {
                        effects.push(expr);
                        return;
                    }
                }
                for id in properties.iter() {
                    let ObjectPropertyKindData::ObjectProperty(property) =
                        ast.object_property_kind_data(ast.get_node_in_sub_range(id))
                    else {
                        unreachable!();
                    };
                    // `ToPropertyKey` runs no user code; see
                    // `effects::computed_keys`.
                    if let PropertyKeyData::Expr(key) = ast.property_key_data(property.key(ast)) {
                        self.collect_effects(ast, key, effects);
                    }
                    self.collect_effects(ast, property.value(ast), effects);
                }
            }
            ExprData::TaggedTemplateExpression(tagged) if tagged.pure(ast) => {
                for slot in tagged.quasi(ast).expressions(ast).iter() {
                    self.collect_effects(ast, ast.get_node_in_sub_range(slot), effects);
                }
            }
            ExprData::NewExpression(new) if self.creates_empty_collection(ast, new) => {}
            ExprData::MemberExpression(_) | ExprData::CallExpression(_)
                if let Some(object) = self.listed_literal(ast, expr) =>
            {
                self.collect_effects(ast, object, effects);
            }
            ExprData::CallExpression(_) | ExprData::NewExpression(_)
                if let Some(arguments) = effects::pure_arguments(ast, expr) =>
            {
                for id in arguments.iter() {
                    let ArgumentData::Expr(argument) =
                        ast.argument_data(ast.get_node_in_sub_range(id))
                    else {
                        unreachable!();
                    };
                    self.collect_effects(ast, argument, effects);
                }
            }
            ExprData::CallExpression(call)
                if self.candidates.pure_calls.contains(expr.node_id()) =>
            {
                let arguments = call.arguments(ast);
                // Spread runs the iterator protocol.
                if has_spread(ast, arguments) {
                    effects.push(expr);
                    return;
                }
                for id in arguments.iter() {
                    let ArgumentData::Expr(argument) =
                        ast.argument_data(ast.get_node_in_sub_range(id))
                    else {
                        unreachable!();
                    };
                    self.collect_effects(ast, argument, effects);
                }
            }
            // `ToString` of a constant cannot call user code or throw.
            ExprData::TemplateLiteral(template)
                if template
                    .expressions(ast)
                    .iter()
                    .all(|id| Value::of(ast, ast.get_node_in_sub_range(id)).is_some()) => {}
            _ => effects.push(expr),
        }
    }
}

/// Rewrites the calls of function expressions in an expression statement;
/// see `iife_forms`.
fn statement_iifes(ast: &mut Ast<'_>, options: &CompressOptions, expr: Expr) -> Expr {
    if !matches!(ast.expr_data(expr), ExprData::SequenceExpression(_)) {
        let mut items = [expr];
        iife_forms(ast, options, &mut items, true);
        return items[0];
    }
    let mut items = Vec::new();
    statements::push_expressions(ast, expr, &mut items);
    if !iife_forms(ast, options, &mut items, true) {
        return expr;
    }
    statements::sequence(ast, &items)
}

/// Gives each call of a function expression in `items`, a sequence whose
/// value is unused when `statement` is set, its shortest form. Returns
/// whether an item changed.
///
/// With `negate_iife`, a call that starts a statement is negated:
/// `!function(){}()` is shorter than `(function(){})()`. With
/// `side_effects`, a negated call whose value is unused elsewhere loses the
/// negation, which needs no parentheses there. `collect_effects` keeps the
/// negation, so a repeated pass does not change either form.
pub(super) fn iife_forms(
    ast: &mut Ast<'_>,
    options: &CompressOptions,
    items: &mut [Expr],
    statement: bool,
) -> bool {
    let mut changed = false;
    let count = items.len();
    for (index, item) in items.iter_mut().enumerate() {
        if statement && index == 0 {
            if options.negate_iife && is_iife(ast, *item) {
                let span = item.span(ast);
                *item = Expr::UnaryExpression(ast.unary_expression(
                    span,
                    *item,
                    UnaryOperator::LogicalNot,
                ));
                changed = true;
            }
        } else if options.side_effects
            && (statement || index + 1 < count)
            && let ExprData::UnaryExpression(unary) = ast.expr_data(*item)
            && unary.operator(ast) == UnaryOperator::LogicalNot
            && is_iife(ast, unary.argument(ast))
        {
            *item = unary.argument(ast);
            changed = true;
        }
    }
    changed
}

/// Whether `expr` calls a function expression.
fn is_iife(ast: &Ast<'_>, expr: Expr) -> bool {
    matches!(ast.expr_data(expr), ExprData::CallExpression(call)
    if matches!(
        ast.expr_data(value::skip_parentheses(ast, call.callee(ast))),
        ExprData::Function(_)
    ))
}

/// Whether `expr` evaluates, if it completes, to a primitive other than a
/// BigInt or a symbol. Operators that convert such values cannot call user
/// code or throw.
fn is_primitive(ast: &Ast<'_>, expr: Expr) -> bool {
    match ast.expr_data(expr) {
        ExprData::StringLiteral(_)
        | ExprData::NumericLiteral(_)
        | ExprData::BooleanLiteral(_)
        | ExprData::NullLiteral(_)
        | ExprData::TemplateLiteral(_) => true,
        ExprData::ParenthesizedExpression(parenthesized) => {
            is_primitive(ast, parenthesized.expression(ast))
        }
        ExprData::SequenceExpression(sequence) => sequence
            .expressions(ast)
            .iter()
            .next_back()
            .is_some_and(|id| is_primitive(ast, ast.get_node_in_sub_range(id))),
        ExprData::UnaryExpression(unary) => match unary.operator(ast) {
            UnaryOperator::Void
            | UnaryOperator::LogicalNot
            | UnaryOperator::Typeof
            | UnaryOperator::Delete => true,
            UnaryOperator::Negate | UnaryOperator::Positive | UnaryOperator::BitwiseNot => {
                is_primitive(ast, unary.argument(ast))
            }
        },
        ExprData::BinaryExpression(binary) => match binary.operator(ast) {
            BinaryOperator::Equal
            | BinaryOperator::NotEqual
            | BinaryOperator::StrictEqual
            | BinaryOperator::StrictNotEqual
            | BinaryOperator::LessThan
            | BinaryOperator::LessThanOrEqual
            | BinaryOperator::GreaterThan
            | BinaryOperator::GreaterThanOrEqual
            | BinaryOperator::In
            | BinaryOperator::Instanceof => true,
            _ => is_primitive(ast, binary.left(ast)) && is_primitive(ast, binary.right(ast)),
        },
        ExprData::LogicalExpression(logical) => {
            is_primitive(ast, logical.left(ast)) && is_primitive(ast, logical.right(ast))
        }
        ExprData::ConditionalExpression(conditional) => {
            is_primitive(ast, conditional.consequent(ast))
                && is_primitive(ast, conditional.alternate(ast))
        }
        _ => false,
    }
}
