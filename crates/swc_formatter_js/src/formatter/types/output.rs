//! A rendered type retains its pending packet and actual right-edge proof.

use swc_next_ecma_ast::{TsType, TsTypeData};

use crate::formatter::comments::ExpressionTail;
use crate::formatter::expressions::{CopiedRawOwner, ExpressionRightEdge};

pub(in crate::formatter) struct TypeOutput<'ast> {
    pub(in crate::formatter) pending: Option<ExpressionTail<'ast>>,
    right_edge: TypeRightEdge,
}

enum TypeRightEdge {
    Closed,
    Copied(TsType),
    Parenthesized(TsType),
}

impl<'ast> TypeOutput<'ast> {
    pub(super) fn from_pending(pending: Option<ExpressionTail<'ast>>) -> Self {
        Self {
            pending,
            right_edge: TypeRightEdge::Closed,
        }
    }

    pub(super) fn closed() -> Self {
        Self::from_pending(None)
    }

    pub(super) fn parenthesized(child: TsType) -> Self {
        Self {
            pending: None,
            right_edge: TypeRightEdge::Parenthesized(child),
        }
    }

    pub(super) fn close_parameter_list(&mut self) {
        if matches!(self.right_edge, TypeRightEdge::Parenthesized(_)) {
            self.right_edge = TypeRightEdge::Closed;
        }
    }

    pub(super) fn could_be_parameters(&self, formatter: &super::Formatter<'_, '_>) -> bool {
        let ast = formatter.ast;
        let data = match self.right_edge {
            TypeRightEdge::Parenthesized(child) => formatter.unwrapped_type_data(child),
            TypeRightEdge::Copied(node) => {
                let TsTypeData::TsParenthesizedType(pair) = ast.ts_type_data(node) else {
                    return false;
                };
                ast.ts_type_data(pair.type_annotation(ast))
            }
            TypeRightEdge::Closed => return false,
        };
        super::context::could_be_parameter(data, ast)
    }

    pub(in crate::formatter) fn expression_right_edge(&self) -> ExpressionRightEdge {
        match self.right_edge {
            TypeRightEdge::Copied(node) => {
                ExpressionRightEdge::SourceFenceCandidate(CopiedRawOwner::Type(node))
            }
            TypeRightEdge::Closed | TypeRightEdge::Parenthesized(_) => ExpressionRightEdge::Closed,
        }
    }

    pub(super) fn copied(node: TsType) -> Self {
        Self {
            pending: None,
            right_edge: TypeRightEdge::Copied(node),
        }
    }
}
