//! Rewrites of comparisons: strict equality between operands of the same
//! type, and negated comparisons.

use swc_next_ecma_ast::{Ast, BinaryExpression, BinaryOperator};

use super::{
    Compressor,
    types::{PrimitiveType, primitive_type},
};

impl Compressor {
    /// Shortens a strict equality whose operands have the same type, such
    /// as `typeof a === "b"`, to `==`.
    pub(super) fn loosen_equality(&self, ast: &mut Ast<'_>, binary: BinaryExpression) {
        let operator = match binary.operator(ast) {
            BinaryOperator::StrictEqual => BinaryOperator::Equal,
            BinaryOperator::StrictNotEqual => BinaryOperator::NotEqual,
            _ => return,
        };
        let left = primitive_type(ast, binary.left(ast));
        if left.is_some() && left == primitive_type(ast, binary.right(ast)) {
            binary.set_operator(ast, operator);
        }
    }
}

/// The operator whose result is the negation of `binary`, so that
/// `!(a == b)` becomes `a != b`.
///
/// A relational comparison is negated only when both operands are strings,
/// which are never `NaN`.
pub(super) fn negated_comparison(
    ast: &Ast<'_>,
    binary: BinaryExpression,
) -> Option<BinaryOperator> {
    let operator = binary.operator(ast);
    if let Some(negated) = negated_equality(operator) {
        return Some(negated);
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
