//! Shortens comparison expressions (`comparisons`, `typeofs`).
//!
//! Loosens same-type strict equality, folds negated comparisons, merges
//! `null`/`undefined` checks, and shortens `typeof` comparisons.
//!
//! ```js
//! // Before
//! typeof a === "undefined";
//! typeof a === "string";
//! a === null || a === void 0;
//! !(a == b);
//!
//! // After
//! "u" < typeof a;
//! "string" == typeof a;
//! a == null;
//! a != b;
//! ```

use swc_next_allocator::wtf8::Wtf8;
use swc_next_ecma_ast::{
    Ast, BinaryExpression, BinaryOperator, Expr, ExprData, GetSpan, LogicalExpression,
    LogicalOperator, SetSpan, Span, UnaryOperator,
};

use super::{
    Compressor, TypeofRewrite,
    booleans::{Context, same_read},
    conditionals::not,
    is_undefined_string,
    types::{PrimitiveType, primitive_type},
    value::{Value, skip_parentheses, string_literal},
};

/// The values that a comparison with `null` or `undefined` matches.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Nullish {
    Null,
    Undefined,
    /// A loose comparison, which matches both.
    Both,
}

/// A comparison of an operand with `null` or `undefined`.
struct NullishComparison {
    binary: BinaryExpression,
    operand: Expr,
    matches: Nullish,
}

impl Compressor {
    /// Rewrites `a === null || a === void 0` and `"u" < typeof a || a === null`
    /// as `a == null`, and `a !== null && a !== void 0` and
    /// `"u" > typeof a && a !== null` as `a != null`, for a read `a` in
    /// `local_references`, in either order and with either operand order.
    /// Also matches left-associated chains such as
    /// `x || a === null || a === void 0`.
    pub(super) fn compress_nullish_check(
        &self,
        ast: &mut Ast<'_>,
        logical: LogicalExpression,
        operator: LogicalOperator,
        right_binary: BinaryExpression,
    ) -> Option<Expr> {
        let (loose, strict) = match operator {
            LogicalOperator::Or => (BinaryOperator::Equal, BinaryOperator::StrictEqual),
            LogicalOperator::And => (BinaryOperator::NotEqual, BinaryOperator::StrictNotEqual),
            LogicalOperator::NullishCoalescing => return None,
        };
        let right = nullish_comparison_binary(ast, right_binary, loose, strict)?;
        let left_expr = skip_parentheses(ast, logical.left(ast));
        if let Some(left) = nullish_comparison(ast, left_expr, loose, strict) {
            return self.merge_nullish_pair(ast, logical.span(ast), left, right, loose);
        }
        if let ExprData::LogicalExpression(prev) = ast.expr_data(left_expr)
            && prev.operator(ast) == operator
            && let Some(left) = nullish_comparison(ast, prev.right(ast), loose, strict)
            && let Some(merged) =
                self.merge_nullish_pair(ast, right.binary.span(ast), left, right, loose)
        {
            logical.set_left(ast, prev.left(ast));
            logical.set_right(ast, merged);
            return Some(Expr::LogicalExpression(logical));
        }
        None
    }

    fn merge_nullish_pair(
        &self,
        ast: &mut Ast<'_>,
        span: swc_next_ecma_ast::Span,
        left: NullishComparison,
        right: NullishComparison,
        loose: BinaryOperator,
    ) -> Option<Expr> {
        if left.matches == right.matches && left.matches != Nullish::Both {
            return None;
        }
        if !same_read(
            ast,
            &self.candidates.local_references,
            left.operand,
            right.operand,
        ) {
            return None;
        }
        let null = Expr::NullLiteral(ast.null_literal(span));
        let binary = left.binary;
        binary.set_left(ast, left.operand);
        binary.set_right(ast, null);
        binary.set_operator(ast, loose);
        binary.set_span(ast, span);
        self.removed_reads
            .borrow_mut()
            .push(skip_parentheses(ast, right.operand).node_id());
        Some(Expr::BinaryExpression(binary))
    }

    /// Rewrites `typeof x == "object" && x !== null` as
    /// `typeof x == "object" && !!x` (or `... && x` in a truthiness context),
    /// and `typeof x != "object" || x === null` as
    /// `typeof x != "object" || !x`, for a local read `x` in
    /// `local_references`.
    ///
    /// Every non-null value whose `typeof` is `"object"` is truthy (including
    /// with respect to `document.all`, whose `typeof` is `"undefined"`), and
    /// `null` is falsy. Also matches left-associated chains such as
    /// `a && typeof x == "object" && x !== null`, where the `typeof` test
    /// immediately precedes the null comparison.
    pub(super) fn compress_typeof_null(
        &self,
        ast: &mut Ast<'_>,
        logical: LogicalExpression,
        operator: LogicalOperator,
        right_binary: BinaryExpression,
        context: Context,
    ) {
        let expect_object = match operator {
            LogicalOperator::And => true,
            LogicalOperator::Or => false,
            LogicalOperator::NullishCoalescing => return,
        };
        let Some((rhs_operand, not_null)) = null_comparison(ast, right_binary) else {
            return;
        };
        let Some(typeof_arg) =
            trailing_typeof_object(ast, logical.left(ast), operator, expect_object)
        else {
            return;
        };
        if !same_read(
            ast,
            &self.candidates.local_references,
            typeof_arg,
            rhs_operand,
        ) {
            return;
        }
        let span = logical.right(ast).span(ast);
        let replacement = if not_null {
            if context.truthy {
                rhs_operand
            } else {
                let negated = not(ast, span, rhs_operand);
                not(ast, span, negated)
            }
        } else {
            not(ast, span, rhs_operand)
        };
        logical.set_right(ast, replacement);
    }

    /// Rewrites `typeof a == "undefined"` as `"u" < typeof a`, and
    /// `typeof a != "undefined"` as `"u" > typeof a`, for strict and loose
    /// equality and either operand order.
    ///
    /// `"undefined"` is the only `typeof` result that is greater than `"u"`:
    /// the other results start with a letter before `u`. No result equals
    /// `"u"`.
    ///
    /// A comparison of a local `var` binding is recorded, and becomes
    /// `a === void 0` when the program exits if the binding always holds a
    /// primitive; see `exit_program`.
    pub(super) fn compress_typeof_undefined(
        &mut self,
        ast: &mut Ast<'_>,
        binary: BinaryExpression,
    ) -> bool {
        let Some((typeof_expr, undefined_is_greater)) = typeof_undefined(ast, binary) else {
            return false;
        };
        let operator = if undefined_is_greater {
            BinaryOperator::LessThan
        } else {
            BinaryOperator::GreaterThan
        };
        let (left, right) = (binary.left(ast), binary.right(ast));
        let (string, typeof_operand) = if left == typeof_expr {
            (right, left)
        } else {
            (left, right)
        };
        if !matches!(ast.expr_data(string), ExprData::StringLiteral(literal)
            if ast.get_wtf8(literal.value(ast)).as_bytes() == b"u")
        {
            let span = if left == string {
                string.span(ast)
            } else {
                start_of(ast, typeof_operand)
            };
            let u = string_literal(ast, span, Wtf8::from_str("u"));
            binary.set_left(ast, u);
        } else if left != string {
            move_before(ast, string, typeof_operand);
            binary.set_left(ast, string);
        }
        if right != typeof_operand {
            binary.set_right(ast, typeof_operand);
        }
        if binary.operator(ast) != operator {
            binary.set_operator(ast, operator);
        }
        let ExprData::UnaryExpression(unary) = ast.expr_data(skip_parentheses(ast, typeof_operand))
        else {
            return true;
        };
        let argument = unary.argument(ast);
        if let Some(&binding) = self.candidates.typeofs.get(&argument.node_id()) {
            self.pending_typeofs.push(TypeofRewrite {
                binary,
                argument,
                binding,
            });
        }
        true
    }

    /// Shortens a strict equality whose operands have the same type, such
    /// as `typeof a === "b"`, to `==`.
    #[inline]
    pub(super) fn loosen_equality_parts(
        &self,
        ast: &mut Ast<'_>,
        binary: BinaryExpression,
        operator: BinaryOperator,
        left_expr: Expr,
        right_expr: Expr,
    ) -> bool {
        let operator = match operator {
            BinaryOperator::StrictEqual => BinaryOperator::Equal,
            BinaryOperator::StrictNotEqual => BinaryOperator::NotEqual,
            _ => return false,
        };
        let left = primitive_type(ast, left_expr);
        if left.is_some() && left == primitive_type(ast, right_expr) {
            binary.set_operator(ast, operator);
            return true;
        }
        false
    }
}

/// Moves a constant compared with a `typeof` result to the left, as in
/// `typeof a == "b"` to `"b" == typeof a`. This matches the `"u" < typeof a`
/// form and compresses better. Moving other constants to the left, as in
/// `a === null` to `null === a`, made the gzip output of the benchmark
/// scripts larger.
///
/// Evaluating a constant has no effect, so the order of the operands is not
/// observable.
pub(super) fn order_operands(ast: &mut Ast<'_>, binary: BinaryExpression) -> bool {
    if !matches!(
        binary.operator(ast),
        BinaryOperator::Equal
            | BinaryOperator::NotEqual
            | BinaryOperator::StrictEqual
            | BinaryOperator::StrictNotEqual
    ) {
        return false;
    }
    let (left, right) = (binary.left(ast), binary.right(ast));
    if is_typeof(ast, left) && Value::of(ast, right).is_some() {
        move_before(ast, right, left);
        binary.set_left(ast, right);
        binary.set_right(ast, left);
        return true;
    }
    false
}

/// Gives a constant that moves in front of `operand` an empty span at the
/// start of `operand`.
///
/// The code generator prints each comment before the first node that starts
/// after the comment. If the constant kept its span, the comments in
/// `operand` would move in front of the constant, and a `/* #__PURE__ */`
/// annotation would no longer mark its call.
fn move_before(ast: &mut Ast<'_>, constant: Expr, operand: Expr) {
    let span = start_of(ast, operand);
    set_constant_span(ast, constant, span);
}

/// An empty span at the start of `expr`.
fn start_of(ast: &Ast<'_>, expr: Expr) -> Span {
    let start = expr.span(ast).start;
    Span::new(start, start)
}

/// Sets the span of a constant that `Value::of` accepts and of its operands.
fn set_constant_span(ast: &mut Ast<'_>, expr: Expr, span: Span) {
    expr.set_span(ast, span);
    match ast.expr_data(expr) {
        ExprData::ParenthesizedExpression(parenthesized) => {
            set_constant_span(ast, parenthesized.expression(ast), span);
        }
        ExprData::UnaryExpression(unary) => set_constant_span(ast, unary.argument(ast), span),
        ExprData::BinaryExpression(binary) => {
            let (left, right) = (binary.left(ast), binary.right(ast));
            set_constant_span(ast, left, span);
            set_constant_span(ast, right, span);
        }
        _ => {}
    }
}

/// The `typeof` operand of a comparison with `"undefined"` and whether the
/// comparison is true when the result is `"undefined"`. Also matches the
/// `"u"` form, so a repeated pass records the same comparisons.
fn typeof_undefined(ast: &Ast<'_>, binary: BinaryExpression) -> Option<(Expr, bool)> {
    let (left, right) = (binary.left(ast), binary.right(ast));
    let operator = binary.operator(ast);
    let (typeof_expr, string, typeof_on_left) = if is_typeof(ast, left) {
        (left, right, true)
    } else if is_typeof(ast, right) {
        (right, left, false)
    } else {
        return None;
    };
    let undefined_is_greater = match operator {
        BinaryOperator::Equal | BinaryOperator::StrictEqual if is_undefined_string(ast, string) => {
            true
        }
        BinaryOperator::NotEqual | BinaryOperator::StrictNotEqual
            if is_undefined_string(ast, string) =>
        {
            false
        }
        // `typeof a > "u"` and `"u" < typeof a`.
        BinaryOperator::GreaterThan | BinaryOperator::LessThan if is_u(ast, string) => {
            (operator == BinaryOperator::GreaterThan) == typeof_on_left
        }
        _ => return None,
    };
    Some((typeof_expr, undefined_is_greater))
}

fn is_typeof(ast: &Ast<'_>, expr: Expr) -> bool {
    matches!(ast.expr_data(skip_parentheses(ast, expr)), ExprData::UnaryExpression(unary)
        if unary.operator(ast) == UnaryOperator::Typeof)
}

fn is_u(ast: &Ast<'_>, expr: Expr) -> bool {
    matches!(ast.expr_data(expr), ExprData::StringLiteral(literal)
        if ast.get_wtf8(literal.value(ast)).as_bytes() == b"u")
}

/// The operator whose result is the negation of `binary`, so that
/// `!(a == b)` becomes `a != b`.
///
/// A relational comparison is negated only when both operands are strings,
/// which are never `NaN`. `"u" < typeof a` negates to `"u" > typeof a`,
/// because no `typeof` result equals `"u"`.
pub(super) fn negated_comparison(
    ast: &Ast<'_>,
    binary: BinaryExpression,
) -> Option<BinaryOperator> {
    let operator = binary.operator(ast);
    if let Some(negated) = negated_equality(operator) {
        return Some(negated);
    }
    // `"u" < typeof a` and `typeof a > "u"` are negated by swapping `<`
    // and `>`.
    if matches!(
        operator,
        BinaryOperator::LessThan | BinaryOperator::GreaterThan
    ) && typeof_undefined(ast, binary).is_some()
    {
        return Some(if operator == BinaryOperator::LessThan {
            BinaryOperator::GreaterThan
        } else {
            BinaryOperator::LessThan
        });
    }
    let negated = match operator {
        BinaryOperator::LessThan => BinaryOperator::GreaterThanOrEqual,
        BinaryOperator::LessThanOrEqual => BinaryOperator::GreaterThan,
        BinaryOperator::GreaterThan => BinaryOperator::LessThanOrEqual,
        BinaryOperator::GreaterThanOrEqual => BinaryOperator::LessThan,
        _ => return None,
    };
    (primitive_type(ast, binary.left(ast)) == Some(PrimitiveType::String)
        && primitive_type(ast, binary.right(ast)) == Some(PrimitiveType::String))
    .then_some(negated)
}

/// The equality operator whose result is the negation of `operator`.
fn negated_equality(operator: BinaryOperator) -> Option<BinaryOperator> {
    Some(match operator {
        BinaryOperator::Equal => BinaryOperator::NotEqual,
        BinaryOperator::NotEqual => BinaryOperator::Equal,
        BinaryOperator::StrictEqual => BinaryOperator::StrictNotEqual,
        BinaryOperator::StrictNotEqual => BinaryOperator::StrictEqual,
        _ => return None,
    })
}

/// Reads `a == null`, `a === void 0`, `"u" < typeof a`,
/// `"undefined" == typeof a`, and the like, with either operand order, for the
/// equality operators `loose` and `strict`.
fn nullish_comparison(
    ast: &Ast<'_>,
    expr: Expr,
    loose: BinaryOperator,
    strict: BinaryOperator,
) -> Option<NullishComparison> {
    let ExprData::BinaryExpression(binary) = ast.expr_data(skip_parentheses(ast, expr)) else {
        return None;
    };
    nullish_comparison_binary(ast, binary, loose, strict)
}

fn nullish_comparison_binary(
    ast: &Ast<'_>,
    binary: BinaryExpression,
    loose: BinaryOperator,
    strict: BinaryOperator,
) -> Option<NullishComparison> {
    let operator = binary.operator(ast);
    let expect_undefined = loose == BinaryOperator::Equal;
    if let Some(operand) = typeof_undefined_operand(ast, binary, expect_undefined) {
        return Some(NullishComparison {
            binary,
            operand,
            matches: Nullish::Undefined,
        });
    }
    if operator != loose && operator != strict {
        return None;
    }
    let (left, right) = (binary.left(ast), binary.right(ast));
    let (value, operand) = match Value::of(ast, right) {
        Some(value) => (value, left),
        None => (Value::of(ast, left)?, right),
    };
    let matches = match value {
        _ if operator == loose => Nullish::Both,
        Value::Null => Nullish::Null,
        Value::Undefined => Nullish::Undefined,
        _ => return None,
    };
    if !matches!(value, Value::Null | Value::Undefined) {
        return None;
    }
    Some(NullishComparison {
        binary,
        operand,
        matches,
    })
}

/// Returns `x` if `binary` tests `typeof x === "undefined"` (or `"u" < typeof x`)
/// when `expect_undefined` is true, or `typeof x !== "undefined"` (or
/// `"u" > typeof x`) when false.
fn typeof_undefined_operand(
    ast: &Ast<'_>,
    binary: BinaryExpression,
    expect_undefined: bool,
) -> Option<Expr> {
    let operator = binary.operator(ast);
    let (left, right) = (binary.left(ast), binary.right(ast));
    if matches!(
        operator,
        BinaryOperator::LessThan | BinaryOperator::GreaterThan
    ) {
        let is_undef_cmp = if is_u(ast, left) && is_typeof(ast, right) {
            operator == BinaryOperator::LessThan
        } else if is_typeof(ast, left) && is_u(ast, right) {
            operator == BinaryOperator::GreaterThan
        } else {
            return None;
        };
        if is_undef_cmp != expect_undefined {
            return None;
        }
        let typeof_expr = if is_typeof(ast, left) { left } else { right };
        let ExprData::UnaryExpression(unary) = ast.expr_data(skip_parentheses(ast, typeof_expr))
        else {
            return None;
        };
        return Some(unary.argument(ast));
    }
    let is_undef_cmp = match operator {
        BinaryOperator::Equal | BinaryOperator::StrictEqual => true,
        BinaryOperator::NotEqual | BinaryOperator::StrictNotEqual => false,
        _ => return None,
    };
    if is_undef_cmp != expect_undefined {
        return None;
    }
    let (typeof_expr, string_expr) = if is_typeof(ast, left) {
        (left, right)
    } else if is_typeof(ast, right) {
        (right, left)
    } else {
        return None;
    };
    if Value::of(ast, string_expr) != Some(Value::String(Wtf8::from_str("undefined"))) {
        return None;
    }
    let ExprData::UnaryExpression(unary) = ast.expr_data(skip_parentheses(ast, typeof_expr)) else {
        return None;
    };
    Some(unary.argument(ast))
}

/// Reads `x !== null`, `x != null`, `x === null`, or `x == null` (in either
/// operand order) and returns `(x, is_not_null)`. Does not match `undefined`.
fn null_comparison(ast: &Ast<'_>, binary: BinaryExpression) -> Option<(Expr, bool)> {
    let not_null = match binary.operator(ast) {
        BinaryOperator::StrictNotEqual | BinaryOperator::NotEqual => true,
        BinaryOperator::StrictEqual | BinaryOperator::Equal => false,
        _ => return None,
    };
    let (left, right) = (binary.left(ast), binary.right(ast));
    if matches!(
        ast.expr_data(skip_parentheses(ast, right)),
        ExprData::NullLiteral(_)
    ) {
        Some((left, not_null))
    } else if matches!(
        ast.expr_data(skip_parentheses(ast, left)),
        ExprData::NullLiteral(_)
    ) {
        Some((right, not_null))
    } else {
        None
    }
}

/// Returns the operand `x` if the rightmost test of `expr` (following
/// left-associated `operator` chains) is `typeof x == "object"` (when
/// `expect_object` is true) or `typeof x != "object"` (when false), for strict
/// or loose equality and either operand order.
fn trailing_typeof_object(
    ast: &Ast<'_>,
    mut expr: Expr,
    operator: LogicalOperator,
    expect_object: bool,
) -> Option<Expr> {
    loop {
        expr = skip_parentheses(ast, expr);
        match ast.expr_data(expr) {
            ExprData::LogicalExpression(logical) if logical.operator(ast) == operator => {
                expr = logical.right(ast);
            }
            ExprData::BinaryExpression(binary) => {
                let matches_op = match binary.operator(ast) {
                    BinaryOperator::Equal | BinaryOperator::StrictEqual => expect_object,
                    BinaryOperator::NotEqual | BinaryOperator::StrictNotEqual => !expect_object,
                    _ => return None,
                };
                if !matches_op {
                    return None;
                }
                let (left, right) = (binary.left(ast), binary.right(ast));
                let (typeof_expr, string) = if is_typeof(ast, left) {
                    (left, right)
                } else if is_typeof(ast, right) {
                    (right, left)
                } else {
                    return None;
                };
                if !matches!(ast.expr_data(skip_parentheses(ast, string)), ExprData::StringLiteral(literal)
                    if ast.get_wtf8(literal.value(ast)).as_bytes() == b"object")
                {
                    return None;
                }
                let ExprData::UnaryExpression(unary) =
                    ast.expr_data(skip_parentheses(ast, typeof_expr))
                else {
                    return None;
                };
                return Some(unary.argument(ast));
            }
            _ => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{minify_no_mangle, minify_stable, no_mangle};
    use crate::{CompressOptions, MinifierOptions};

    #[test]
    fn typeof_object_null_checks() {
        let output = minify_no_mangle("function f(x){return \"object\"==typeof x&&x!==null}");
        assert_eq!(output, "function f(x){return\"object\"==typeof x&&!!x}");

        let output = minify_no_mangle("function f(x){return typeof x===\"object\"&&x!==null}");
        assert_eq!(output, "function f(x){return\"object\"==typeof x&&!!x}");

        let output = minify_no_mangle("function f(x){if(typeof x===\"object\"&&x!==null)a()}");
        assert_eq!(output, "function f(x){\"object\"==typeof x&&x&&a()}");

        let output = minify_no_mangle("function f(x){return typeof x!==\"object\"||x===null}");
        assert_eq!(output, "function f(x){return\"object\"!=typeof x||!x}");

        let output = minify_no_mangle("function f(x){return typeof x===\"object\"&&x!=null}");
        assert_eq!(output, "function f(x){return\"object\"==typeof x&&!!x}");

        let output = minify_no_mangle("function f(x){return typeof x!==\"object\"||x==null}");
        assert_eq!(output, "function f(x){return\"object\"!=typeof x||!x}");

        let output = minify_no_mangle("function f(a,x){return a&&typeof x===\"object\"&&x!==null}");
        assert_eq!(
            output,
            "function f(a,x){return a&&\"object\"==typeof x&&!!x}"
        );

        let output = minify_no_mangle("function f(x){return typeof x===\"object\"&&a()&&x!==null}");
        assert_eq!(
            output,
            "function f(x){return\"object\"==typeof x&&a()&&x!==null}"
        );

        let output = minify_no_mangle("function f(){return typeof g===\"object\"&&g!==null}");
        assert_eq!(output, "function f(){return\"object\"==typeof g&&g!==null}");

        let output = minify_no_mangle("function f(o){return typeof o.x===\"object\"&&o.x!==null}");
        assert_eq!(
            output,
            "function f(o){return\"object\"==typeof o.x&&o.x!==null}"
        );

        let output = minify_no_mangle("function f(x){return typeof x===\"object\"&&x!==void 0}");
        assert_eq!(
            output,
            "function f(x){return\"object\"==typeof x&&x!==void 0}"
        );
    }

    #[test]
    fn typeof_nullish_checks() {
        let no_mangle = no_mangle();

        let input = "function f(x){return typeof x==='undefined'||x===null}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){return x==null}");

        let input = "function f(x){return x!==null&&typeof x!=='undefined'}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){return x!=null}");

        let input = "function f(a,x){return a||typeof x==='undefined'||x===null}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(a,x){return a||x==null}");

        let input = "function f(){return typeof g==='undefined'||g===null}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(){return\"u\"<typeof g||g===null}");
    }

    #[test]
    fn typeof_scoped_bindings() {
        let no_mangle = no_mangle();
        let typeofs_only = MinifierOptions {
            compress: Some(CompressOptions {
                typeofs: true,
                ..CompressOptions::disabled()
            }),
            mangle: None,
        };

        let output = minify_stable(
            "function f(){var x;return()=>typeof x==='undefined'}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){var x;return()=>x===void 0}");

        let output = minify_stable(
            "function f(){var x;class C{static{use(typeof x==='undefined')}}return C}",
            &no_mangle,
        );
        assert_eq!(
            output,
            "function f(){var x;class C{static{use(x===void 0)}}return C}"
        );

        let output = minify_stable(
            "function f(a=1){var x;return[a,typeof x==='undefined']}",
            &no_mangle,
        );
        assert_eq!(output, "function f(a=1){var x;return[a,x===void 0]}");

        let output = minify_stable(
            "function g(){function h(a){return typeof a==='undefined'}function f(){var x;return h(x)}return f}",
            &no_mangle,
        );
        assert_eq!(
            output,
            "function g(){return function(){var x;return x===void 0}}"
        );

        let output = minify_stable(
            "function f(){var x;return typeof x==='undefined'}",
            &typeofs_only,
        );
        assert_eq!(output, "function f(){var x;return x===void 0}");
    }
}
