use swc_next_ecma_ast::{
    Ast, BinaryExpression, BinaryOperator, Expr, LogicalExpression, LogicalOperator, Precedence,
    UnaryOperator, UpdateOperator,
};

#[derive(Clone, Copy)]
pub(crate) enum Binaryish {
    Binary(BinaryExpression),
    Logical(LogicalExpression),
}

impl Binaryish {
    pub(crate) fn parts(self, ast: &Ast<'_>) -> (Expr, BinaryishOperator, Expr) {
        match self {
            Self::Binary(e) => (
                e.left(ast),
                BinaryishOperator::Binary(e.operator(ast)),
                e.right(ast),
            ),
            Self::Logical(e) => (
                e.left(ast),
                BinaryishOperator::Logical(e.operator(ast)),
                e.right(ast),
            ),
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(crate) enum BinaryishOperator {
    Binary(BinaryOperator),
    Logical(LogicalOperator),
}

impl BinaryishOperator {
    pub(crate) fn precedence(self) -> Precedence {
        match self {
            Self::Binary(op) => op.precedence(),
            Self::Logical(op) => op.precedence(),
        }
    }

    // `<`, `|`, and `&` can extend a type in a cast or type argument list.
    // Instantiations need grouping before `<`, `>`, `+`, and `-`. TypeScript's
    // scanner also starts `>=`, `>>`, and `>>>` with `>`. `in` treats its left
    // operand as a property key for source map name recovery.
    pub(crate) fn following_context(self) -> ExprContext {
        let continues_type = ExprContext::WRAP_TS_CAST | ExprContext::WRAP_TS_COMPARISON;
        match self {
            Self::Binary(BinaryOperator::LessThan) => {
                continues_type | ExprContext::NO_INSTANTIATION
            }
            Self::Binary(BinaryOperator::BitwiseOr | BinaryOperator::BitwiseAnd) => continues_type,
            Self::Binary(BinaryOperator::In) => ExprContext::PROPERTY_KEY,
            Self::Binary(
                BinaryOperator::GreaterThan
                | BinaryOperator::GreaterThanOrEqual
                | BinaryOperator::RightShift
                | BinaryOperator::UnsignedRightShift
                | BinaryOperator::Add
                | BinaryOperator::Subtract,
            ) => ExprContext::NO_INSTANTIATION,
            _ => ExprContext::empty(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum OperatorCode {
    Binary(BinaryOperator),
    Assignment,
    Unary(UnaryOperator),
    Update(UpdateOperator, bool),
    TsNonNull,
    TsTypeOpen,
    TsTypeClose,
}

// Binary and logical expressions share this frame because either kind can
// appear on the left spine of the other. Keeping the state on one reusable
// heap-backed stack avoids overflowing the native stack for deeply nested ASTs.
#[derive(Clone, Copy)]
pub(crate) struct BinaryFrame {
    pub(crate) right: Expr,
    pub(crate) operator: BinaryishOperator,
    pub(crate) forbid_in: bool,
    pub(crate) wrap: bool,
    pub(crate) right_level: Precedence,
    pub(crate) right_context: ExprContext,
}

bitflags::bitflags! {
    // Keep recursive printing context in one scalar instead of packing separate booleans.
    #[derive(Clone, Copy, Default)]
    pub(crate) struct ExprContext: u8 {
        const IN_NEW_CALLEE = 1 << 0;
        const WRAP_TS_CAST = 1 << 1;
        const NO_INSTANTIATION = 1 << 2;
        const OMIT_NESTED_NEW_ARGS = 1 << 3;
        const WRAP_TS_COMPARISON = 1 << 4;
        const PROPERTY_KEY = 1 << 5;
    }
}

impl ExprContext {
    pub(crate) fn before_comma(may_close_type_arguments: bool) -> Self {
        if may_close_type_arguments {
            Self::WRAP_TS_COMPARISON
        } else {
            Self::empty()
        }
    }

    pub(crate) fn comparison_tail(self, grouped: bool) -> Self {
        self.inside_group(grouped) & Self::WRAP_TS_COMPARISON
    }

    pub(crate) fn inside_group(self, grouped: bool) -> Self {
        if grouped { Self::empty() } else { self }
    }

    // Prefix expressions and transparent chains end in their operand, so the
    // following-token restriction on instantiations reaches that operand.
    pub(crate) fn instantiation_tail(self, grouped: bool) -> Self {
        self.inside_group(grouped) & Self::NO_INSTANTIATION
    }
}
