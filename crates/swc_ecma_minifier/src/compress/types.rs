//! Inference of the primitive type of an expression's value.

use swc_next_ecma_ast::{AssignmentOperator, Ast, BinaryOperator, Expr, ExprData, UnaryOperator};

use super::value::skip_parentheses_data;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum PrimitiveType {
    String,
    Boolean,
    Number,
}

/// Maximum nesting of operands that the inference follows. Deeper operands
/// have an unknown type, which keeps each query cheap.
const MAX_DEPTH: u32 = 16;

/// The type of the value of `expr`, when it is known to be a string, a
/// boolean, or a number. An expression that can only produce such a value
/// or throw, such as `+a`, has that type too.
#[inline]
pub(super) fn primitive_type(ast: &Ast<'_>, expr: Expr) -> Option<PrimitiveType> {
    primitive_type_data(ast, ast.expr_data(expr))
}

#[inline]
pub(super) fn primitive_type_data(ast: &Ast<'_>, data: ExprData) -> Option<PrimitiveType> {
    match data {
        ExprData::StringLiteral(_) | ExprData::TemplateLiteral(_) => Some(PrimitiveType::String),
        ExprData::BooleanLiteral(_) => Some(PrimitiveType::Boolean),
        ExprData::NumericLiteral(_) => Some(PrimitiveType::Number),
        ExprData::UnaryExpression(_)
        | ExprData::BinaryExpression(_)
        | ExprData::LogicalExpression(_)
        | ExprData::ConditionalExpression(_)
        | ExprData::SequenceExpression(_)
        | ExprData::AssignmentExpression(_)
        | ExprData::ParenthesizedExpression(_) => infer_data(ast, data, 0),
        _ => None,
    }
}

#[inline]
fn infer(ast: &Ast<'_>, expr: Expr, depth: u32) -> Option<PrimitiveType> {
    infer_data(ast, ast.expr_data(expr), depth)
}

#[inline(never)]
fn infer_data(ast: &Ast<'_>, data: ExprData, depth: u32) -> Option<PrimitiveType> {
    if depth > MAX_DEPTH {
        return None;
    }
    let depth = depth + 1;
    let data = match data {
        ExprData::ParenthesizedExpression(parenthesized) => {
            skip_parentheses_data(ast, parenthesized.expression(ast)).1
        }
        other => other,
    };
    match data {
        ExprData::StringLiteral(_) | ExprData::TemplateLiteral(_) => Some(PrimitiveType::String),
        ExprData::BooleanLiteral(_) => Some(PrimitiveType::Boolean),
        ExprData::NumericLiteral(_) => Some(PrimitiveType::Number),
        ExprData::UnaryExpression(unary) => match unary.operator(ast) {
            UnaryOperator::Typeof => Some(PrimitiveType::String),
            UnaryOperator::LogicalNot | UnaryOperator::Delete => Some(PrimitiveType::Boolean),
            // `ToNumber` throws for a BigInt.
            UnaryOperator::Positive => Some(PrimitiveType::Number),
            // The operand is not a BigInt, so the result is a number.
            UnaryOperator::Negate | UnaryOperator::BitwiseNot => {
                infer(ast, unary.argument(ast), depth).map(|_| PrimitiveType::Number)
            }
            UnaryOperator::Void => None,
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
            | BinaryOperator::Instanceof => Some(PrimitiveType::Boolean),
            BinaryOperator::Add => addition(ast, binary.left(ast), binary.right(ast), depth),
            // `ToNumber` throws for a BigInt.
            BinaryOperator::UnsignedRightShift => Some(PrimitiveType::Number),
            // Mixing a number with a BigInt throws, so one operand that is
            // not a BigInt makes the result a number.
            BinaryOperator::Subtract
            | BinaryOperator::Multiply
            | BinaryOperator::Divide
            | BinaryOperator::Modulo
            | BinaryOperator::Exponent
            | BinaryOperator::LeftShift
            | BinaryOperator::RightShift
            | BinaryOperator::BitwiseOr
            | BinaryOperator::BitwiseXor
            | BinaryOperator::BitwiseAnd => infer(ast, binary.right(ast), depth)
                .or_else(|| infer(ast, binary.left(ast), depth))
                .map(|_| PrimitiveType::Number),
        },
        // The result is one of the operands.
        ExprData::LogicalExpression(logical) => {
            let left = infer(ast, logical.left(ast), depth)?;
            (infer(ast, logical.right(ast), depth) == Some(left)).then_some(left)
        }
        ExprData::ConditionalExpression(conditional) => {
            let consequent = infer(ast, conditional.consequent(ast), depth)?;
            (infer(ast, conditional.alternate(ast), depth) == Some(consequent))
                .then_some(consequent)
        }
        ExprData::SequenceExpression(sequence) => {
            let last = sequence.expressions(ast).iter().next_back()?;
            infer(ast, ast.get_node_in_sub_range(last), depth)
        }
        ExprData::AssignmentExpression(assignment) => {
            let right = assignment.right(ast);
            match assignment.operator(ast) {
                AssignmentOperator::Assign => infer(ast, right, depth),
                AssignmentOperator::AddAssign => (infer(ast, right, depth)?
                    == PrimitiveType::String)
                    .then_some(PrimitiveType::String),
                AssignmentOperator::UnsignedRightShiftAssign => Some(PrimitiveType::Number),
                AssignmentOperator::SubtractAssign
                | AssignmentOperator::MultiplyAssign
                | AssignmentOperator::DivideAssign
                | AssignmentOperator::ModuloAssign
                | AssignmentOperator::ExponentAssign
                | AssignmentOperator::LeftShiftAssign
                | AssignmentOperator::RightShiftAssign
                | AssignmentOperator::BitwiseOrAssign
                | AssignmentOperator::BitwiseXorAssign
                | AssignmentOperator::BitwiseAndAssign => {
                    infer(ast, right, depth).map(|_| PrimitiveType::Number)
                }
                AssignmentOperator::LogicalOrAssign
                | AssignmentOperator::LogicalAndAssign
                | AssignmentOperator::NullishAssign => None,
            }
        }
        _ => None,
    }
}

/// The type of `left + right`. A string operand makes the result a string,
/// and numbers and booleans add to a number.
///
/// Concatenation chains nest on the left, so the left operands are followed
/// in a loop.
fn addition(ast: &Ast<'_>, mut left: Expr, right: Expr, depth: u32) -> Option<PrimitiveType> {
    let mut numeric = true;
    let mut operand = |expr| match infer(ast, expr, depth) {
        Some(PrimitiveType::String) => true,
        Some(_) => false,
        None => {
            numeric = false;
            false
        }
    };
    if operand(right) {
        return Some(PrimitiveType::String);
    }
    loop {
        match skip_parentheses_data(ast, left).1 {
            ExprData::BinaryExpression(binary) if binary.operator(ast) == BinaryOperator::Add => {
                if operand(binary.right(ast)) {
                    return Some(PrimitiveType::String);
                }
                left = binary.left(ast);
            }
            data => {
                if match infer_data(ast, data, depth) {
                    Some(PrimitiveType::String) => true,
                    Some(_) => false,
                    None => {
                        numeric = false;
                        false
                    }
                } {
                    return Some(PrimitiveType::String);
                }
                break;
            }
        }
    }
    numeric.then_some(PrimitiveType::Number)
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;

    use super::{PrimitiveType, primitive_type};
    use crate::compress::tests::{expression, parse};

    fn type_of(source: &str) -> Option<PrimitiveType> {
        let allocator = Allocator::new();
        let ast = parse(&allocator, source);
        primitive_type(&ast, expression(&ast))
    }

    #[test]
    fn inference() {
        assert_eq!(type_of("`a${b}`"), Some(PrimitiveType::String));

        assert_eq!(type_of("a + 'b'"), Some(PrimitiveType::String));

        assert_eq!(type_of("'a' + b + c"), Some(PrimitiveType::String));

        assert_eq!(type_of("a + b"), None);

        assert_eq!(type_of("1 + !a"), Some(PrimitiveType::Number));

        assert_eq!(type_of("1 + a + 2"), None);

        assert_eq!(type_of("a - b"), None);

        assert_eq!(type_of("a * 2"), Some(PrimitiveType::Number));

        assert_eq!(type_of("-a"), None);

        assert_eq!(type_of("~!a"), Some(PrimitiveType::Number));

        assert_eq!(type_of("+a"), Some(PrimitiveType::Number));

        assert_eq!(type_of("a >>> b"), Some(PrimitiveType::Number));

        assert_eq!(type_of("a ? 'b' : `c`"), Some(PrimitiveType::String));

        assert_eq!(type_of("a ? 'b' : 1"), None);

        assert_eq!(type_of("a && 1"), None);

        assert_eq!(type_of("!a || b < c"), Some(PrimitiveType::Boolean));

        assert_eq!(type_of("(a, 1)"), Some(PrimitiveType::Number));

        assert_eq!(type_of("a = b ? 'c' : 'd'"), Some(PrimitiveType::String));

        assert_eq!(type_of("a += 'b'"), Some(PrimitiveType::String));

        assert_eq!(type_of("a += 1"), None);

        assert_eq!(type_of("a -= b"), None);

        assert_eq!(type_of("a ||= 'b'"), None);

        assert_eq!(type_of("void 0"), None);
    }
}
