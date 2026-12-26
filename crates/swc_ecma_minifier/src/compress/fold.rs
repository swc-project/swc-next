//! Constant folding, numeric/string identities, literal member folding, and
//! literal spread flattening (`evaluate`).
//!
//! ```js
//! // Before
//! const a = 1 + 2;
//! const b = [10, 20][1];
//! const c = [...[1, 2], 3];
//!
//! // After
//! const a = 3;
//! const b = 20;
//! const c = [1, 2, 3];
//! ```

use swc_next_allocator::wtf8::{Wtf8, Wtf8Buf};
use swc_next_ecma_ast::{
    Argument, ArgumentData, ArrayExpression, Ast, BinaryExpression, BinaryOperator, Expr, ExprData,
    GetSpan, MemberExpression, ObjectExpression, ObjectProperty, ObjectPropertyKindData,
    PropertyKey, PropertyKeyData, PropertyKind, Span, TemplateLiteral, UnaryExpression,
    UnaryOperator,
};

use super::{
    Compressor,
    booleans::{self, Context, KEPT_MEMBER, NAMING_POSITION, TYPEOF_MEMBER},
    number, quoted_length, reduce, statements, substitution_length, template_quasi_length, types,
    unbound_value, undefined,
    value::{self, Value, skip_parentheses},
};

impl Compressor {
    /// Folds a unary or binary expression whose operands are constant.
    pub(super) fn fold(&self, ast: &mut Ast<'_>, node: Expr) -> Option<Expr> {
        match ast.expr_data(node) {
            ExprData::UnaryExpression(unary) => {
                let operator = unary.operator(ast);
                self.fold_unary(ast, node, unary, operator)
            }
            ExprData::BinaryExpression(binary) => self.fold_binary(ast, node, binary),
            _ => None,
        }
    }

    /// Folds a unary expression whose operand is constant.
    ///
    /// Operands are compressed before this runs, so a constant operand is
    /// already in a form `Value::of` reads. The result replaces the
    /// expression only if it prints shorter, which also stops canonical
    /// forms such as `!0`, `-1`, and `void 0` from being rebuilt.
    #[inline]
    pub(super) fn fold_unary(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        unary: UnaryExpression,
        operator: UnaryOperator,
    ) -> Option<Expr> {
        let arg = unary.argument(ast);
        let arg_data = ast.expr_data(arg);
        self.fold_unary_arg(ast, node, arg, arg_data, operator)
    }

    pub(super) fn fold_unary_arg(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        arg: Expr,
        arg_data: ExprData,
        operator: UnaryOperator,
    ) -> Option<Expr> {
        // Canonical forms (`!0`, `!1`, `-1`, `void 0`) can never fold shorter.
        if let ExprData::NumericLiteral(literal) = arg_data {
            let v = literal.value(ast);
            match operator {
                UnaryOperator::LogicalNot if self.options.booleans && (v == 0.0 || v == 1.0) => {
                    return None;
                }
                UnaryOperator::Negate if v.is_finite() && !v.is_sign_negative() => {
                    return None;
                }
                UnaryOperator::Void if v == 0.0 && !v.is_sign_negative() => {
                    return None;
                }
                _ => {}
            }
        }
        if let Some(argument) = Value::of_data(ast, arg_data) {
            // A non-finite argument prints as a parenthesized division.
            let parentheses = match argument {
                Value::Number(value) if !value.is_finite() => 2,
                _ => 0,
            };
            if let Some(value) = Value::unary(operator, argument) {
                let cost = unary_operator_cost(operator) + self.cost(argument) + parentheses;
                if self.cost(value) < cost {
                    let span = node.span(ast);
                    return self.value_expr(ast, span, value);
                }
            }
        }
        if operator == UnaryOperator::Positive
            && types::primitive_type_data(ast, arg_data) == Some(types::PrimitiveType::Number)
        {
            return Some(arg);
        }
        None
    }

    /// Folds a binary expression whose operands are constant, simplifies
    /// numeric/string identity operations, or merges adjacent string constants
    /// across an addition chain.
    pub(super) fn fold_binary(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        binary: BinaryExpression,
    ) -> Option<Expr> {
        let operator = binary.operator(ast);
        let left_expr = binary.left(ast);
        let right_expr = binary.right(ast);
        if let Some(left) = Value::of(ast, left_expr) {
            let right_val = Value::of(ast, right_expr);
            self.fold_binary_with_left(ast, node, operator, left_expr, right_expr, left, right_val)
        } else {
            self.fold_binary_without_left(ast, node, operator, left_expr, right_expr)
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn fold_binary_with_left(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        operator: BinaryOperator,
        left_expr: Expr,
        right_expr: Expr,
        left: Value<'_>,
        right_val: Option<Value<'_>>,
    ) -> Option<Expr> {
        if let Some(right) = right_val
            && let Some(value) = Value::binary(ast, operator, left, right)
        {
            let cost = self.cost(left) + binary_operator_cost(operator) + self.cost(right);
            if self.cost(value) < cost {
                let span = node.span(ast);
                return self.value_expr(ast, span, value);
            }
        }
        match operator {
            BinaryOperator::Add => {
                if left == Value::String(Wtf8::from_str(""))
                    && types::primitive_type(ast, right_expr) == Some(types::PrimitiveType::String)
                {
                    return Some(right_expr);
                }
                self.fold_string_add_chain(ast, node, left_expr, right_expr, Some(left), right_val)
            }
            BinaryOperator::Multiply | BinaryOperator::Divide | BinaryOperator::Subtract => self
                .fold_numeric_identity(
                    ast,
                    node.span(ast),
                    operator,
                    left_expr,
                    right_expr,
                    Some(left),
                    right_val,
                ),
            BinaryOperator::BitwiseOr | BinaryOperator::BitwiseXor | BinaryOperator::BitwiseAnd => {
                fold_redundant_int32(ast, operator, left_expr, right_expr, Some(left), right_val)
            }
            _ => None,
        }
    }

    pub(super) fn fold_binary_without_left(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        operator: BinaryOperator,
        left_expr: Expr,
        right_expr: Expr,
    ) -> Option<Expr> {
        match operator {
            BinaryOperator::Add => {
                let right_val = Value::of(ast, right_expr)?;
                if right_val == Value::String(Wtf8::from_str(""))
                    && types::primitive_type(ast, left_expr) == Some(types::PrimitiveType::String)
                {
                    return Some(left_expr);
                }
                self.fold_string_add_chain(ast, node, left_expr, right_expr, None, Some(right_val))
            }
            BinaryOperator::Multiply | BinaryOperator::Divide | BinaryOperator::Subtract => {
                let right_val = Value::of(ast, right_expr)?;
                self.fold_numeric_identity(
                    ast,
                    node.span(ast),
                    operator,
                    left_expr,
                    right_expr,
                    None,
                    Some(right_val),
                )
            }
            BinaryOperator::BitwiseOr
            | BinaryOperator::BitwiseXor
            | BinaryOperator::BitwiseAnd
            | BinaryOperator::LeftShift
            | BinaryOperator::RightShift => {
                let right_val = Value::of(ast, right_expr)?;
                fold_redundant_int32(ast, operator, left_expr, right_expr, None, Some(right_val))
            }
            _ => None,
        }
    }

    /// Simplifies `x * 1`, `1 * x`, `x / 1`, `x - 0` to `+x` (or `x` when
    /// already known to be a number) and `x * -1` / `-1 * x` to `-x` for known
    /// non-BigInt primitives, when the result prints no longer.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn fold_numeric_identity(
        &self,
        ast: &mut Ast<'_>,
        span: Span,
        operator: BinaryOperator,
        left_expr: Expr,
        right_expr: Expr,
        left_val: Option<Value<'_>>,
        right_val: Option<Value<'_>>,
    ) -> Option<Expr> {
        let to_plus = |ast: &mut Ast<'_>, expr: Expr, is_left: bool| -> Option<Expr> {
            if types::primitive_type(ast, expr) == Some(types::PrimitiveType::Number) {
                return Some(expr);
            }
            if unary_adds_parens_over_binary(ast, expr, operator, is_left) {
                return None;
            }
            Some(Expr::UnaryExpression(ast.unary_expression(
                span,
                expr,
                UnaryOperator::Positive,
            )))
        };
        let to_negate = |ast: &mut Ast<'_>, expr: Expr| -> Option<Expr> {
            let inner = skip_parentheses(ast, expr);
            if matches!(
                ast.expr_data(inner),
                ExprData::UnaryExpression(u) if u.operator(ast) == UnaryOperator::Negate
            ) {
                return None;
            }
            let non_bigint = types::primitive_type(ast, inner).is_some()
                || matches!(Value::of(ast, inner), Some(Value::Null | Value::Undefined));
            if !non_bigint {
                return None;
            }
            Some(Expr::UnaryExpression(ast.unary_expression(
                span,
                expr,
                UnaryOperator::Negate,
            )))
        };
        match operator {
            BinaryOperator::Multiply => {
                if right_val == Some(Value::Number(1.0)) {
                    to_plus(ast, left_expr, true)
                } else if left_val == Some(Value::Number(1.0)) {
                    to_plus(ast, right_expr, false)
                } else if right_val == Some(Value::Number(-1.0)) {
                    to_negate(ast, left_expr)
                } else if left_val == Some(Value::Number(-1.0)) {
                    to_negate(ast, right_expr)
                } else {
                    None
                }
            }
            BinaryOperator::Divide if right_val == Some(Value::Number(1.0)) => {
                to_plus(ast, left_expr, true)
            }
            BinaryOperator::Subtract if matches!(right_val, Some(Value::Number(n)) if n == 0.0 && !n.is_sign_negative()) => {
                to_plus(ast, left_expr, true)
            }
            _ => None,
        }
    }

    /// Approximate printed length of the expression `value_expr` builds.
    /// BigInt values are never built. Comparisons that consume one, such as
    /// `1n === 1`, still fold.
    pub(super) fn cost(&self, value: Value<'_>) -> usize {
        reduce::cost(value, self.options.booleans).unwrap_or(usize::MAX / 4)
    }

    /// Builds the shortest expression for a constant value. Returns `None`
    /// for BigInt, whose value is not tracked.
    pub(super) fn value_expr(
        &self,
        ast: &mut Ast<'_>,
        span: Span,
        value: Value<'_>,
    ) -> Option<Expr> {
        Some(match value {
            Value::Undefined => undefined(ast, span),
            Value::Null => Expr::NullLiteral(ast.null_literal(span)),
            Value::Boolean(value) if self.options.booleans => {
                let argument = number(ast, span, if value { 0.0 } else { 1.0 });
                Expr::UnaryExpression(ast.unary_expression(
                    span,
                    argument,
                    UnaryOperator::LogicalNot,
                ))
            }
            Value::Boolean(value) => Expr::BooleanLiteral(ast.boolean_literal(span, value)),
            Value::Number(value) if value.is_finite() => {
                let literal = number(ast, span, value.abs());
                if !value.is_sign_negative() {
                    return Some(literal);
                }
                Expr::UnaryExpression(ast.unary_expression(span, literal, UnaryOperator::Negate))
            }
            Value::Number(value) => {
                let numerator = if value.is_nan() { 0.0 } else { 1.0 };
                let mut left = number(ast, span, numerator);
                if value == f64::NEG_INFINITY {
                    left = Expr::UnaryExpression(ast.unary_expression(
                        span,
                        left,
                        UnaryOperator::Negate,
                    ));
                }
                let right = number(ast, span, 0.0);
                Expr::BinaryExpression(ast.binary_expression(
                    span,
                    left,
                    right,
                    BinaryOperator::Divide,
                ))
            }
            Value::String(value) => {
                let value = ast.add_wtf8(value);
                let raw = ast.empty_utf8();
                Expr::StringLiteral(ast.string_literal(span, value, raw))
            }
            Value::BigInt => return None,
        })
    }

    pub(super) fn compress_template(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        template: TemplateLiteral,
    ) -> Option<Expr> {
        let span = node.span(ast);
        if template.expressions(ast).is_empty() {
            let quasi = ast.get_node_in_sub_range(template.quasis(ast).iter().next()?);
            if quasi.is_cooked_undefined(ast) {
                return None;
            }
            let cooked = ast.get_wtf8(quasi.cooked(ast));
            let raw = ast.get_utf8(quasi.raw(ast));
            if !raw.is_empty() && raw.len() <= cooked.len() {
                return None;
            }
            if quoted_length(cooked) < 2 + template_quasi_length(cooked) {
                let owned = cooked.to_owned();
                let value = ast.add_wtf8(&owned);
                let raw = ast.empty_utf8();
                return Some(Expr::StringLiteral(ast.string_literal(span, value, raw)));
            }
            return None;
        }
        if let Some((value, length)) = Value::template(
            ast,
            template,
            |expr| Value::of(ast, expr),
            |value| substitution_length(value, self.options.booleans),
        ) && let Value::String(text) = value
            && quoted_length(text) <= length
        {
            return self.value_expr(ast, span, value);
        }
        if let Some(folded) = self.fold_partial_template(ast, span, template) {
            return Some(folded);
        }
        unwrap_single_string_template(ast, template)
    }

    /// Folds reads of known array literal elements (`[a(), b()][1]` ->
    /// `(a(), b())`) and known object literal data properties
    /// (`{ x: 1, y: 2 }.y` -> `2`).
    pub(super) fn fold_member(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        member: MemberExpression,
        flags: booleans::Flags,
    ) -> Option<Expr> {
        if flags & KEPT_MEMBER != 0 {
            return None;
        }
        let object = skip_parentheses(ast, member.object(ast));
        let naming_position = flags & NAMING_POSITION != 0;
        let folded = match ast.expr_data(object) {
            ExprData::ArrayExpression(array) => {
                self.fold_array_member(ast, member, array, naming_position)?
            }
            ExprData::ObjectExpression(object) => {
                self.fold_object_member(ast, member, object, naming_position)?
            }
            _ => return None,
        };
        let (mut result, built_sequence) = folded;
        let context = Context::from_flags(flags);
        if context.flags() != 0 {
            result = self.compress_moved(ast, result, context.flags());
        } else if built_sequence && self.options.collapse_vars {
            result = self
                .collapse_sequence(ast, result, context)
                .unwrap_or(result);
        }
        if flags & TYPEOF_MEMBER != 0 {
            let inner = skip_parentheses(ast, result);
            if matches!(ast.expr_data(inner), ExprData::IdentifierReference(_))
                && !self.candidates.flags.is_pure_read(inner.node_id())
            {
                result = unbound_value(ast, node.span(ast), result);
            }
        }
        Some(result)
    }

    fn fold_array_member(
        &self,
        ast: &mut Ast<'_>,
        member: MemberExpression,
        array: ArrayExpression,
        naming_position: bool,
    ) -> Option<(Expr, bool)> {
        if !member.computed(ast) {
            return None;
        }
        let elements = array.elements(ast);
        let target = array_index(ast, member.property(ast), elements.len())?;
        let mut before = Vec::new();
        let mut selected = None;
        let mut after = Vec::new();
        for (index, id) in elements.iter().enumerate() {
            let Some(element) = ast.get_node_in_sub_range(id) else {
                if index == target {
                    return None;
                }
                continue;
            };
            let ArgumentData::Expr(expr) = ast.argument_data(element) else {
                return None;
            };
            if index < target {
                before.push(expr);
            } else if index == target {
                selected = Some(expr);
            } else {
                after.push(expr);
            }
        }
        let replace = |ast: &mut Ast<'_>, old: Expr, new: Expr| {
            let slot = elements.iter().find(|&id| {
                ast.get_node_in_sub_range(id).is_some_and(|element| {
                    matches!(ast.argument_data(element), ArgumentData::Expr(expr) if expr == old)
                })
            });
            if let Some(slot) = slot {
                elements.replace_slot(ast, slot, Some(Argument::Expr(new)));
            }
        };
        self.finish_literal_member(ast, before, selected?, after, replace, naming_position)
    }

    fn fold_object_member(
        &self,
        ast: &mut Ast<'_>,
        member: MemberExpression,
        object: ObjectExpression,
        naming_position: bool,
    ) -> Option<(Expr, bool)> {
        let target = member_property_key(ast, member)?;
        if target.as_bytes() == b"__proto__" {
            return None;
        }
        let properties = object.properties(ast);
        let mut entries = Vec::with_capacity(properties.len());
        let mut winner = None;
        for id in properties.iter() {
            let ObjectPropertyKindData::ObjectProperty(property) =
                ast.object_property_kind_data(ast.get_node_in_sub_range(id))
            else {
                return None;
            };
            let key = object_property_key(ast, property)?;
            if key.as_bytes() == b"__proto__" {
                return None;
            }
            let index = entries.len();
            if key.as_bytes() == target.as_bytes() {
                winner = Some(index);
            }
            entries.push(property);
        }
        let winner_index = winner?;
        let winner = entries[winner_index];
        if winner.kind(ast) != PropertyKind::Init || winner.method(ast) {
            return None;
        }
        let selected = winner.value(ast);
        if crate::mangle::takes_name(
            ast,
            selected,
            self.options.keep_fn_names,
            self.options.keep_class_names,
        ) {
            return None;
        }
        let mut before = Vec::new();
        let mut after = Vec::new();
        for (index, &property) in entries.iter().enumerate() {
            if index == winner_index
                || property.kind(ast) != PropertyKind::Init
                || property.method(ast)
            {
                continue;
            }
            let value = property.value(ast);
            if self.keeps_discarded_named_value(ast, value) {
                return None;
            }
            if index < winner_index {
                before.push(value);
            } else {
                after.push(value);
            }
        }
        let replace = |ast: &mut Ast<'_>, old: Expr, new: Expr| {
            if let Some(property) = entries.iter().find(|property| property.value(ast) == old) {
                // The key does not name the class in `{ a: [class {}] }`.
                let new = if crate::mangle::takes_name(ast, new, false, true) {
                    unbound_value(ast, new.span(ast), new)
                } else {
                    new
                };
                property.set_value(ast, new);
            }
        };
        self.finish_literal_member(ast, before, selected, after, replace, naming_position)
    }

    /// Reads `selected` out of an array or object literal, with the effects
    /// of the other values. `replace` replaces a value in the literal.
    fn finish_literal_member(
        &self,
        ast: &mut Ast<'_>,
        before: Vec<Expr>,
        mut selected: Expr,
        after: Vec<Expr>,
        replace: impl FnOnce(&mut Ast<'_>, Expr, Expr),
        naming_position: bool,
    ) -> Option<(Expr, bool)> {
        let selected_constant = Value::of(ast, selected).is_some();
        let mut after_effects = Vec::new();
        for expr in after {
            self.collect_discarded_effects(ast, expr, &mut after_effects);
            if !after_effects.is_empty() && !selected_constant {
                // Collecting the effects can negate a test in place, so the
                // literal that stays holds the collected effects.
                if after_effects != [expr] {
                    let effects = statements::sequence(ast, &after_effects);
                    replace(ast, expr, effects);
                }
                return None;
            }
        }
        let mut effects = Vec::new();
        for expr in before {
            self.collect_discarded_effects(ast, expr, &mut effects);
        }
        effects.extend(after_effects);
        let inner = skip_parentheses(ast, selected);
        if self.unnamed.contains(inner.node_id())
            && (!effects.is_empty() || !naming_position)
            && let ExprData::SequenceExpression(sequence) = ast.expr_data(inner)
            && let Some(id) = sequence.expressions(ast).iter().next_back()
        {
            selected = ast.get_node_in_sub_range(id);
        }
        if effects.is_empty() {
            Some((selected, false))
        } else {
            statements::push_expressions(ast, skip_parentheses(ast, selected), &mut effects);
            Some((statements::sequence(ast, &effects), true))
        }
    }

    pub(super) fn collect_discarded_effects(
        &self,
        ast: &mut Ast<'_>,
        expr: Expr,
        effects: &mut Vec<Expr>,
    ) {
        if self.options.side_effects {
            self.collect_effects(ast, expr, effects);
        } else if Value::of(ast, expr).is_none() {
            effects.push(expr);
        }
    }
}

fn unary_operator_cost(operator: UnaryOperator) -> usize {
    match operator {
        UnaryOperator::Typeof => "typeof ".len(),
        UnaryOperator::Void => "void ".len(),
        UnaryOperator::Delete => "delete ".len(),
        UnaryOperator::Negate
        | UnaryOperator::Positive
        | UnaryOperator::LogicalNot
        | UnaryOperator::BitwiseNot => 1,
    }
}

fn binary_operator_cost(operator: BinaryOperator) -> usize {
    match operator {
        BinaryOperator::StrictEqual
        | BinaryOperator::StrictNotEqual
        | BinaryOperator::UnsignedRightShift => 3,
        BinaryOperator::Equal
        | BinaryOperator::NotEqual
        | BinaryOperator::LessThanOrEqual
        | BinaryOperator::GreaterThanOrEqual
        | BinaryOperator::Exponent
        | BinaryOperator::LeftShift
        | BinaryOperator::RightShift
        | BinaryOperator::In => 2,
        BinaryOperator::Instanceof => " instanceof ".len(),
        BinaryOperator::LessThan
        | BinaryOperator::GreaterThan
        | BinaryOperator::Add
        | BinaryOperator::Subtract
        | BinaryOperator::Multiply
        | BinaryOperator::Divide
        | BinaryOperator::Modulo
        | BinaryOperator::BitwiseOr
        | BinaryOperator::BitwiseXor
        | BinaryOperator::BitwiseAnd => 1,
    }
}

/// Returns the canonical non-negative array index `< len` that `key` names,
/// if `key` is a constant number or canonical decimal index string.
fn array_index(ast: &Ast<'_>, key: PropertyKey, len: usize) -> Option<usize> {
    let PropertyKeyData::Expr(expr) = ast.property_key_data(key) else {
        return None;
    };
    match Value::of(ast, expr)? {
        Value::Number(value) => {
            if value >= 0.0 && value.is_finite() && value.fract() == 0.0 && value < len as f64 {
                Some(value as usize)
            } else {
                None
            }
        }
        Value::String(text) => {
            let text = text.as_str()?;
            let index = match text.as_bytes() {
                [b'0'] => 0,
                [b'1'..=b'9', rest @ ..] if rest.iter().all(u8::is_ascii_digit) => {
                    text.parse::<usize>().ok()?
                }
                _ => return None,
            };
            (index < len).then_some(index)
        }
        _ => None,
    }
}

pub(super) enum StaticKey<'a> {
    Borrowed(&'a [u8]),
    Owned(Wtf8Buf),
}

impl StaticKey<'_> {
    #[inline]
    pub(super) fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Borrowed(bytes) => bytes,
            Self::Owned(buffer) => buffer.as_bytes(),
        }
    }
}

pub(super) fn value_to_property_key(value: Value<'_>) -> Option<StaticKey<'_>> {
    Some(match value {
        Value::Undefined => StaticKey::Borrowed(b"undefined"),
        Value::Null => StaticKey::Borrowed(b"null"),
        Value::Boolean(value) => StaticKey::Borrowed(if value { b"true" } else { b"false" }),
        Value::String(text) => StaticKey::Borrowed(text.as_bytes()),
        Value::Number(_) => {
            let mut buffer = Wtf8Buf::new();
            value.push_string(&mut buffer)?;
            StaticKey::Owned(buffer)
        }
        Value::BigInt => return None,
    })
}

fn member_property_key<'a>(ast: &Ast<'a>, member: MemberExpression) -> Option<StaticKey<'a>> {
    match ast.property_key_data(member.property(ast)) {
        PropertyKeyData::IdentifierName(name) if !member.computed(ast) => {
            Some(StaticKey::Borrowed(ast.get_utf8(name.name(ast)).as_bytes()))
        }
        PropertyKeyData::Expr(expr) if member.computed(ast) => {
            value_to_property_key(Value::of(ast, expr)?)
        }
        _ => None,
    }
}

fn object_property_key<'a>(ast: &Ast<'a>, property: ObjectProperty) -> Option<StaticKey<'a>> {
    match ast.property_key_data(property.key(ast)) {
        PropertyKeyData::IdentifierName(name) if !property.computed(ast) => {
            Some(StaticKey::Borrowed(ast.get_utf8(name.name(ast)).as_bytes()))
        }
        PropertyKeyData::Expr(expr) if !property.computed(ast) => match ast.expr_data(expr) {
            ExprData::StringLiteral(literal) => Some(StaticKey::Borrowed(
                ast.get_wtf8(literal.value(ast)).as_bytes(),
            )),
            ExprData::NumericLiteral(literal) => {
                value_to_property_key(Value::Number(literal.value(ast)))
            }
            _ => None,
        },
        PropertyKeyData::Expr(expr) => value_to_property_key(Value::of(ast, expr)?),
        _ => None,
    }
}

/// Whether wrapping `expr` in unary `+` would require parentheses that `expr`
/// did not need as an operand of `outer` (for example `a + b - 0` vs `+(a + b)`).
pub(super) fn unary_adds_parens_over_binary(
    ast: &Ast<'_>,
    expr: Expr,
    outer: BinaryOperator,
    is_left: bool,
) -> bool {
    let ExprData::BinaryExpression(inner) = ast.expr_data(skip_parentheses(ast, expr)) else {
        return false;
    };
    let inner_op = inner.operator(ast);
    match outer {
        BinaryOperator::Subtract if is_left => matches!(
            inner_op,
            BinaryOperator::Add
                | BinaryOperator::Subtract
                | BinaryOperator::Multiply
                | BinaryOperator::Divide
                | BinaryOperator::Modulo
                | BinaryOperator::Exponent
        ),
        BinaryOperator::Multiply | BinaryOperator::Divide if is_left => matches!(
            inner_op,
            BinaryOperator::Multiply
                | BinaryOperator::Divide
                | BinaryOperator::Modulo
                | BinaryOperator::Exponent
        ),
        BinaryOperator::Multiply if !is_left => inner_op == BinaryOperator::Exponent,
        _ => false,
    }
}

/// Simplifies comparisons between a known boolean expression and a boolean
/// constant: `b === true` / `b == !0` / `b !== false` -> `b`, and
/// `b === false` / `b == !1` / `b !== true` -> `negate(b)`.
pub(super) fn fold_bool_comparison(
    ast: &mut Ast<'_>,
    operator: BinaryOperator,
    left: Expr,
    right: Expr,
) -> Option<Expr> {
    let (other, flag) = match (Value::of(ast, left), Value::of(ast, right)) {
        (Some(Value::Boolean(b)), None) => (right, b),
        (None, Some(Value::Boolean(b))) => (left, b),
        _ => return None,
    };
    fold_bool_comparison_operand(ast, operator, other, flag)
}

pub(super) fn fold_bool_comparison_operand(
    ast: &mut Ast<'_>,
    operator: BinaryOperator,
    other: Expr,
    flag: bool,
) -> Option<Expr> {
    let equal = match operator {
        BinaryOperator::Equal | BinaryOperator::StrictEqual => true,
        BinaryOperator::NotEqual | BinaryOperator::StrictNotEqual => false,
        _ => return None,
    };
    if types::primitive_type(ast, other) != Some(types::PrimitiveType::Boolean) {
        return None;
    }
    if equal == flag {
        Some(other)
    } else {
        Some(booleans::negate(ast, other, false))
    }
}

/// Drops redundant signed 32-bit integer coercions (`x | 0`, `x ^ 0`, `x << 0`,
/// `x >> 0`, `x & -1`) when `x` is already guaranteed to evaluate to an `Int32`.
pub(super) fn fold_redundant_int32(
    ast: &Ast<'_>,
    operator: BinaryOperator,
    left_expr: Expr,
    right_expr: Expr,
    left_val: Option<Value<'_>>,
    right_val: Option<Value<'_>>,
) -> Option<Expr> {
    let candidate = match operator {
        BinaryOperator::BitwiseOr | BinaryOperator::BitwiseXor => {
            if right_val == Some(Value::Number(0.0)) {
                left_expr
            } else if left_val == Some(Value::Number(0.0)) {
                right_expr
            } else {
                return None;
            }
        }
        BinaryOperator::LeftShift | BinaryOperator::RightShift => {
            if right_val == Some(Value::Number(0.0)) {
                left_expr
            } else {
                return None;
            }
        }
        BinaryOperator::BitwiseAnd => {
            if right_val == Some(Value::Number(-1.0)) {
                left_expr
            } else if left_val == Some(Value::Number(-1.0)) {
                right_expr
            } else {
                return None;
            }
        }
        _ => return None,
    };
    is_int32_expr(ast, candidate, 0).then_some(candidate)
}

fn is_non_bigint_operand(ast: &Ast<'_>, expr: Expr) -> bool {
    types::primitive_type(ast, expr).is_some()
        || matches!(Value::of(ast, expr), Some(Value::Null | Value::Undefined))
}

/// Whether `expr` is guaranteed to produce a signed 32-bit integer `Number`
/// (never a `BigInt`, `-0`, `NaN`, or out-of-range float) or throw.
fn is_int32_expr(ast: &Ast<'_>, expr: Expr, depth: u32) -> bool {
    if depth >= 8 {
        return false;
    }
    let expr = skip_parentheses(ast, expr);
    match ast.expr_data(expr) {
        ExprData::NumericLiteral(n) => {
            let v = n.value(ast);
            v.is_finite()
                && v.fract() == 0.0
                && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&v)
                && !(v == 0.0 && v.is_sign_negative())
        }
        ExprData::UnaryExpression(u) if u.operator(ast) == UnaryOperator::BitwiseNot => {
            is_non_bigint_operand(ast, u.argument(ast))
        }
        ExprData::BinaryExpression(b) => match b.operator(ast) {
            BinaryOperator::BitwiseOr
            | BinaryOperator::BitwiseAnd
            | BinaryOperator::BitwiseXor
            | BinaryOperator::LeftShift
            | BinaryOperator::RightShift => {
                is_non_bigint_operand(ast, b.left(ast)) || is_non_bigint_operand(ast, b.right(ast))
            }
            BinaryOperator::UnsignedRightShift => {
                matches!(
                    Value::of(ast, b.right(ast)),
                    Some(Value::Number(n)) if (value::to_uint32(n) & 31) >= 1
                )
            }
            _ => false,
        },
        ExprData::ConditionalExpression(c) => {
            is_int32_expr(ast, c.consequent(ast), depth + 1)
                && is_int32_expr(ast, c.alternate(ast), depth + 1)
        }
        _ => false,
    }
}

/// Unwraps `` `${s}` `` to `s` when `s` is already guaranteed to be a string.
pub(super) fn unwrap_single_string_template(
    ast: &Ast<'_>,
    template: TemplateLiteral,
) -> Option<Expr> {
    let exprs = template.expressions(ast);
    let quasis = template.quasis(ast);
    if exprs.len() != 1 || quasis.len() != 2 {
        return None;
    }
    let mut q_iter = quasis.iter();
    let q0 = ast.get_node_in_sub_range(q_iter.next()?);
    let q1 = ast.get_node_in_sub_range(q_iter.next()?);
    if q0.is_cooked_undefined(ast)
        || q1.is_cooked_undefined(ast)
        || !ast.get_wtf8(q0.cooked(ast)).is_empty()
        || !ast.get_wtf8(q1.cooked(ast)).is_empty()
    {
        return None;
    }
    let expr = ast.get_node_in_sub_range(exprs.iter().next()?);
    (types::primitive_type(ast, expr) == Some(types::PrimitiveType::String)).then_some(expr)
}

/// Whether `array` has no sparse holes (`[a, , b]`), so spreading it yields its
/// exact elements.
pub(super) fn is_dense_array(ast: &Ast<'_>, array: ArrayExpression) -> bool {
    array
        .elements(ast)
        .iter()
        .all(|slot| ast.get_node_in_sub_range(slot).is_some())
}

pub(super) fn is_dense_array_literal(ast: &Ast<'_>, expr: Expr) -> bool {
    matches!(
        ast.expr_data(skip_parentheses(ast, expr)),
        ExprData::ArrayExpression(inner) if is_dense_array(ast, inner)
    )
}

/// Whether spreading `expr` into an object literal is a pure no-op (`null`,
/// `undefined`, booleans, numbers, and BigInts have no own enumerable
/// properties; strings do and must be kept).
pub(super) fn is_noop_object_spread(ast: &Ast<'_>, expr: Expr) -> bool {
    matches!(
        Value::of(ast, expr),
        Some(Value::Null | Value::Undefined | Value::Boolean(_) | Value::Number(_) | Value::BigInt)
    )
}

fn is_non_computed_proto(ast: &Ast<'_>, prop: ObjectProperty) -> bool {
    if prop.computed(ast) {
        return false;
    }
    match ast.property_key_data(prop.key(ast)) {
        PropertyKeyData::IdentifierName(id) => ast.get_utf8(id.name(ast)) == "__proto__",
        PropertyKeyData::Expr(expr) => matches!(
            ast.expr_data(skip_parentheses(ast, expr)),
            ExprData::StringLiteral(s) if ast.get_wtf8(s.value(ast)).as_bytes() == b"__proto__"
        ),
    }
}

/// Whether all properties of `object` are plain own data properties or spreads
/// that can be flattened directly into an enclosing object literal.
pub(super) fn is_flattenable_object(ast: &Ast<'_>, object: ObjectExpression) -> bool {
    object.properties(ast).iter().all(|slot| {
        match ast.object_property_kind_data(ast.get_node_in_sub_range(slot)) {
            ObjectPropertyKindData::SpreadElement(_) => true,
            ObjectPropertyKindData::ObjectProperty(prop) => {
                prop.kind(ast) == PropertyKind::Init
                    && !prop.method(ast)
                    && !is_non_computed_proto(ast, prop)
            }
        }
    })
}

pub(super) fn is_flattenable_object_spread(ast: &Ast<'_>, expr: Expr) -> bool {
    let expr = skip_parentheses(ast, expr);
    is_noop_object_spread(ast, expr)
        || matches!(ast.expr_data(expr), ExprData::ObjectExpression(inner) if is_flattenable_object(ast, inner))
}

/// Exact ECMAScript strict equality (`===`) for non-BigInt constant values.
pub(super) fn values_strict_eq(left: Value<'_>, right: Value<'_>) -> Option<bool> {
    if left == Value::BigInt || right == Value::BigInt {
        return None;
    }
    Some(match (left, right) {
        (Value::Undefined, Value::Undefined) | (Value::Null, Value::Null) => true,
        (Value::Boolean(a), Value::Boolean(b)) => a == b,
        (Value::Number(a), Value::Number(b)) => a == b,
        (Value::String(a), Value::String(b)) => a == b,
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::{minify_compress_stable, minify_stable, no_mangle};
    use crate::CompressOptions;

    #[test]
    fn array_literal_member_fold() {
        let default = CompressOptions::default();

        let output = minify_compress_stable("function f(a,b){return[a(),b()][1]}", default.clone());
        assert_eq!(output, "function f(a,b){return a(),b()}");

        let output = minify_compress_stable("function f(a,b){return[a(),b()][0]}", default.clone());
        assert_eq!(output, "function f(a,b){return[a(),b()][0]}");

        let output = minify_compress_stable("function f(b){return[1,b()][0]}", default.clone());
        assert_eq!(output, "function f(b){return b(),1}");

        let output =
            minify_compress_stable("function f(a,b){return[a(),1,b()][1]}", default.clone());
        assert_eq!(output, "function f(a,b){return a(),b(),1}");

        let output = minify_compress_stable("function f(a){return[a(),1,2][0]}", default.clone());
        assert_eq!(output, "function f(a){return a()}");

        let output = minify_compress_stable("function f(){return[10,20][\"1\"]}", default.clone());
        assert_eq!(output, "function f(){return 20}");

        let output = minify_compress_stable("function f(){return[10,20][-0]}", default.clone());
        assert_eq!(output, "function f(){return 10}");

        let output = minify_compress_stable("function f(){return[10,20][\"01\"]}", default.clone());
        assert_eq!(output, "function f(){return[10,20][\"01\"]}");

        let output = minify_compress_stable("function f(){return[10,20][\"-0\"]}", default.clone());
        assert_eq!(output, "function f(){return[10,20][\"-0\"]}");

        let output = minify_compress_stable("function f(){return[,1][0]}", default.clone());
        assert_eq!(output, "function f(){return[,1][0]}");

        let output = minify_compress_stable("function f(){return[,1][1]}", default.clone());
        assert_eq!(output, "function f(){return 1}");

        let output = minify_compress_stable("function f(a){return[...a,1][1]}", default.clone());
        assert_eq!(output, "function f(a){return[...a,1][1]}");

        let output = minify_compress_stable("function f(a){return[1,...a][0]}", default.clone());
        assert_eq!(output, "function f(a){return[1,...a][0]}");

        let output = minify_compress_stable("function f(){return[1][2]}", default.clone());
        assert_eq!(output, "function f(){return[1][2]}");

        let output = minify_compress_stable("function f(b){if([1,!!b][1])g()}", default.clone());
        assert_eq!(output, "function f(b){b&&g()}");

        let output = minify_compress_stable(
            "function f(b){const a=[1,!!b];if(a[1])g()}",
            default.clone(),
        );
        assert_eq!(output, "function f(b){b&&g()}");

        let output =
            minify_compress_stable("function f(){let x=g();return[x,1][1]}", default.clone());
        assert_eq!(output, "function f(){return g(),1}");

        let output = minify_compress_stable(
            "function f(p){var x=g();if(p)x=1;return[x,2][1]}",
            default.clone(),
        );
        assert_eq!(output, "function f(p){var x=g();return p&&(x=1),x,2}");

        let output = minify_compress_stable("function f(a){return[a,2][1]}", default.clone());
        assert_eq!(output, "function f(a){return 2}");

        let no_eval = CompressOptions {
            evaluate: false,
            ..CompressOptions::default()
        };
        let output = minify_compress_stable("function f(a,b){return[a(),b()][1]}", no_eval);
        assert_eq!(output, "function f(a,b){return[a(),b()][1]}");
    }

    #[test]
    fn object_literal_member_fold() {
        let default = CompressOptions::default();

        let output =
            minify_compress_stable("function f(){return { x: 1, y: 2 }.y}", default.clone());
        assert_eq!(output, "function f(){return 2}");

        let output = minify_compress_stable(
            "function f(){const o={x:1,y:2};return o.y}",
            default.clone(),
        );
        assert_eq!(output, "function f(){return 2}");

        let output = minify_compress_stable("function f(a){return{x:a(),x:2}.x}", default.clone());
        assert_eq!(output, "function f(a){return a(),2}");

        let output = minify_compress_stable("function f(b){return{x:1,y:b()}.x}", default.clone());
        assert_eq!(output, "function f(b){return b(),1}");

        let output =
            minify_compress_stable("function f(a,b){return{x:a(),y:b()}.x}", default.clone());
        assert_eq!(output, "function f(a,b){return{x:a(),y:b()}.x}");

        let output = minify_compress_stable("function f(a){return{x:a(),y:2}.x}", default.clone());
        assert_eq!(output, "function f(a){return a()}");

        let output =
            minify_compress_stable("function f(){return{1.5:2}[\"1.5\"]}", default.clone());
        assert_eq!(output, "function f(){return 2}");

        let output = minify_compress_stable("function f(){return{[0/0]:3}[0/0]}", default.clone());
        assert_eq!(output, "function f(){return 3}");

        let output = minify_compress_stable(
            "function f(){return{get x(){return 1},x:2}.x}",
            default.clone(),
        );
        assert_eq!(output, "function f(){return 2}");

        let output =
            minify_compress_stable("function f(){return{get x(){return 1}}.x}", default.clone());
        assert_eq!(output, "function f(){return{get x(){return 1}}.x}");

        let output =
            minify_compress_stable("function f(){return{x:1,set x(v){}}.x}", default.clone());
        assert_eq!(output, "function f(){return{x:1,set x(v){}}.x}");

        let output =
            minify_compress_stable("function f(p){return{__proto__:p,x:1}.x}", default.clone());
        assert_eq!(output, "function f(p){return{__proto__:p,x:1}.x}");

        let output = minify_compress_stable("function f(){return{x:1}.__proto__}", default.clone());
        assert_eq!(output, "function f(){return{x:1}.__proto__}");

        let output = minify_compress_stable("function f(){return{x:1}.toString}", default.clone());
        assert_eq!(output, "function f(){return{x:1}.toString}");

        let output = minify_compress_stable("function f(k){return{[k]:1,x:2}.x}", default.clone());
        assert_eq!(output, "function f(k){return{[k]:1,x:2}.x}");

        let output = minify_compress_stable("function f(o){return{...o,x:1}.x}", default.clone());
        assert_eq!(output, "function f(o){return{...o,x:1}.x}");

        let output = minify_compress_stable(
            "function f(){return{m(){return super.x}}.m}",
            default.clone(),
        );
        assert_eq!(output, "function f(){return{m(){return super.x}}.m}");

        let output = minify_compress_stable(
            "function f(){return{x:(0,function(){})}.x}",
            default.clone(),
        );
        assert_eq!(output, "function f(){return function(){}}");

        let no_eval = CompressOptions {
            evaluate: false,
            ..CompressOptions::default()
        };
        let output = minify_compress_stable("function f(){return{x:1,y:2}.y}", no_eval);
        assert_eq!(output, "function f(){return{x:1,y:2}.y}");
    }

    #[test]
    fn literal_member_fold_guards() {
        let default = CompressOptions::default();

        let output = minify_compress_stable("function f(fn){return[fn][0]()}", default.clone());
        assert_eq!(output, "function f(fn){return[fn][0]()}");

        let output = minify_compress_stable("function f(fn){return[fn][0]?.()}", default.clone());
        assert_eq!(output, "function f(fn){return[fn][0]?.()}");

        let output = minify_compress_stable("function f(g){return{g}.g()}", default.clone());
        assert_eq!(output, "function f(g){return{g}.g()}");

        let output = minify_compress_stable(
            "function f(){const o={m(){return this}};return o.m()}",
            default.clone(),
        );
        assert_eq!(output, "function f(){return{m(){return this}}.m()}");

        let output = minify_compress_stable("function f(fn){return[fn][0]`x`}", default.clone());
        assert_eq!(output, "function f(fn){return[fn][0]`x`}");

        let output = minify_compress_stable("function f(g){return{g}.g`x`}", default.clone());
        assert_eq!(output, "function f(g){return{g}.g`x`}");

        let output = minify_compress_stable("function f(a){return delete[a][0]}", default.clone());
        assert_eq!(output, "function f(a){return delete[a][0]}");

        let output = minify_compress_stable("function f(){return delete{a:1}.a}", default.clone());
        assert_eq!(output, "function f(){return delete{a:1}.a}");

        let output = minify_compress_stable(
            "function f(){return typeof[undeclared][0]}",
            default.clone(),
        );
        assert_eq!(output, "function f(){return typeof(0,undeclared)}");

        let output = minify_compress_stable(
            "function f(){return typeof{x:undeclared}.x}",
            default.clone(),
        );
        assert_eq!(output, "function f(){return typeof(0,undeclared)}");

        let output = minify_compress_stable("function f(){return typeof[1][0]}", default.clone());
        assert_eq!(output, "function f(){return typeof 1}");

        let output = minify_compress_stable("function f(){return typeof[10][0]}", default.clone());
        assert_eq!(output, "function f(){return\"number\"}");

        let output = minify_compress_stable(
            "function f(){const g=[function(){}][0];return use(g),g.name}",
            default.clone(),
        );
        assert_eq!(
            output,
            "function f(){let g=(0,function(){});return use(g),g.name}"
        );

        let output = minify_compress_stable(
            "function f(){const g={x:function(){}}.x;return use(g),g.name}",
            default.clone(),
        );
        assert_eq!(
            output,
            "function f(){let g=(0,function(){});return use(g),g.name}"
        );

        let keep_names = CompressOptions {
            keep_fn_names: true,
            keep_class_names: true,
            ..CompressOptions::default()
        };
        let output =
            minify_compress_stable("function f(){return{x:function(){}}.x}", keep_names.clone());
        assert_eq!(output, "function f(){return{x:function(){}}.x}");

        let output =
            minify_compress_stable("function f(){return{x:class{}}.x}", keep_names.clone());
        assert_eq!(output, "function f(){return{x:class{}}.x}");

        let output = minify_compress_stable(
            "function f(r){return{Plugin:class{static{r(this)}},value:1}.value}",
            keep_names.clone(),
        );
        assert_eq!(
            output,
            "function f(r){return{Plugin:class{static{r(this)}},value:1}.value}"
        );

        let output = minify_compress_stable(
            "function f(r){return{value:1,Plugin:class{static{r(this)}}}.value}",
            keep_names.clone(),
        );
        assert_eq!(
            output,
            "function f(r){return{value:1,Plugin:class{static{r(this)}}}.value}"
        );

        let output = minify_compress_stable(
            "function f(){return{Plugin:class{},fn:function(){},value:1}.value}",
            keep_names.clone(),
        );
        assert_eq!(output, "function f(){return 1}");

        let output = minify_compress_stable(
            "function f(r){return[{Plugin:class{static{r(this)}}},1][1]}",
            keep_names.clone(),
        );
        assert_eq!(
            output,
            "function f(r){return{Plugin:class{static{r(this)}}},1}"
        );

        let keep_names_no_side_effects = CompressOptions {
            side_effects: false,
            ..keep_names
        };
        let output = minify_compress_stable(
            "function f(){return{fn:function(){},value:1}.value}",
            keep_names_no_side_effects,
        );
        assert_eq!(
            output,
            "function f(){return{fn:function(){},value:1}.value}"
        );
    }

    #[test]
    fn numeric_and_string_identities() {
        let no_mangle = no_mangle();

        let output = minify_stable("function f(x){return x*1}", &no_mangle);
        assert_eq!(output, "function f(x){return+x}");

        let output = minify_stable("function f(x){return 1*x}", &no_mangle);
        assert_eq!(output, "function f(x){return+x}");

        let output = minify_stable("function f(x){return x/1}", &no_mangle);
        assert_eq!(output, "function f(x){return+x}");

        let output = minify_stable("function f(x){return x-0}", &no_mangle);
        assert_eq!(output, "function f(x){return+x}");

        let output = minify_stable("function f(x){return (x|0)*1}", &no_mangle);
        assert_eq!(output, "function f(x){return x|0}");

        let output = minify_stable("function f(x){return +(x|0)}", &no_mangle);
        assert_eq!(output, "function f(x){return x|0}");

        let output = minify_stable("function f(x){return +(+x)}", &no_mangle);
        assert_eq!(output, "function f(x){return+x}");

        let output = minify_stable("function f(a,b){return a+b-0}", &no_mangle);
        assert_eq!(output, "function f(a,b){return a+b-0}");

        let output = minify_stable("function f(x){return (x|0)*-1}", &no_mangle);
        assert_eq!(output, "function f(x){return-(x|0)}");

        let output = minify_stable("function f(x){return x*-1}", &no_mangle);
        assert_eq!(output, "function f(x){return x*-1}");

        let output = minify_stable("function f(x){return ''+typeof x}", &no_mangle);
        assert_eq!(output, "function f(x){return typeof x}");

        let output = minify_stable("function f(x){return `${x}`+''}", &no_mangle);
        assert_eq!(output, "function f(x){return`${x}`}");

        let output = minify_stable("function f(x){return ''+x}", &no_mangle);
        assert_eq!(output, "function f(x){return\"\"+x}");
    }

    #[test]
    fn boolean_comparisons() {
        let no_mangle = no_mangle();

        let output = minify_stable(
            "function f(a,B){return(a instanceof B)===false}",
            &no_mangle,
        );
        assert_eq!(output, "function f(a,B){return!(a instanceof B)}");

        let output = minify_stable("function f(a,B){return(a instanceof B)==true}", &no_mangle);
        assert_eq!(output, "function f(a,B){return a instanceof B}");

        let output = minify_stable("function f(x){return!!x==!0}", &no_mangle);
        assert_eq!(output, "function f(x){return!!x}");

        let output = minify_stable("function f(x){return x===true}", &no_mangle);
        assert_eq!(output, "function f(x){return x===!0}");
    }

    #[test]
    fn redundant_int32_coercions() {
        let no_mangle = no_mangle();

        let output = minify_stable("function f(x){return(x&255)>>0}", &no_mangle);
        assert_eq!(output, "function f(x){return x&255}");

        let output = minify_stable("function f(x){return x&65535|0}", &no_mangle);
        assert_eq!(output, "function f(x){return x&65535}");

        let output = minify_stable("function f(x){return(x>>>1)|0}", &no_mangle);
        assert_eq!(output, "function f(x){return x>>>1}");

        let output = minify_stable("function f(x){return(x>>>0)|0}", &no_mangle);
        assert_eq!(output, "function f(x){return x>>>0|0}");

        let output = minify_stable("function f(x,y){return(x&y)|0}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x&y|0}");
    }

    #[test]
    fn single_string_template_unwrap() {
        let no_mangle = no_mangle();

        let output = minify_stable("function f(x){return`${typeof x}`}", &no_mangle);
        assert_eq!(output, "function f(x){return typeof x}");

        let output = minify_stable("function f(x){return`${x}`}", &no_mangle);
        assert_eq!(output, "function f(x){return`${x}`}");
    }

    #[test]
    fn literal_spread_flattening() {
        let no_mangle = no_mangle();

        let output = minify_stable("function f(a,b){return[1,...[a,b],...[],2]}", &no_mangle);
        assert_eq!(output, "function f(a,b){return[1,a,b,2]}");

        let output = minify_stable("function f(){return[...[1,,2]]}", &no_mangle);
        assert_eq!(output, "function f(){return[...[1,,2]]}");

        let output = minify_stable("function f(a,b){return g(1,...[a,b],...[])}", &no_mangle);
        assert_eq!(output, "function f(a,b){return g(1,a,b)}");

        let output = minify_stable("function f(a){return new C(...[a,2])}", &no_mangle);
        assert_eq!(output, "function f(a){return new C(a,2)}");

        let output = minify_stable("function f(){return g(...[,],1)}", &no_mangle);
        assert_eq!(output, "function f(){return g(...[,],1)}");

        let output = minify_stable(
            "Array.prototype[Symbol.iterator]=h;function f(a){return[...[a]]}",
            &no_mangle,
        );
        assert_eq!(
            output,
            "function f(a){return[...[a]]}Array.prototype[Symbol.iterator]=h;"
        );

        let output = minify_stable(
            "function f(x){return{...{},a:1,...{b:2,...x},...null,...void 0,...!0,...1}}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x){return{a:1,b:2,...x}}");

        let output = minify_stable("function f(){return{...'ab'}}", &no_mangle);
        assert_eq!(output, "function f(){return{...\"ab\"}}");

        let output = minify_stable("function f(){return{...void g()}}", &no_mangle);
        assert_eq!(output, "function f(){return{...void g()}}");

        let output = minify_stable("function f(){return{...{get a(){return 1}}}}", &no_mangle);
        assert_eq!(output, "function f(){return{...{get a(){return 1}}}}");

        let output = minify_stable("function f(p){return{...{__proto__:p}}}", &no_mangle);
        assert_eq!(output, "function f(p){return{...{__proto__:p}}}");

        let output = minify_stable("function f(p){return{...{['__proto__']:p}}}", &no_mangle);
        assert_eq!(output, "function f(p){return{[\"__proto__\"]:p}}");

        let output = minify_stable("function f(){return{...{m(){return super.x}}}}", &no_mangle);
        assert_eq!(output, "function f(){return{...{m(){return super.x}}}}");
    }
}
