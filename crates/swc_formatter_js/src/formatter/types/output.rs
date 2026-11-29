//! A rendered type retains its pending packet and actual right-edge proof.

use swc_next_ecma_ast::TsType;

use crate::formatter::comments::ExpressionTail;
use crate::formatter::expressions::{CopiedRawOwner, ExpressionOutput, ExpressionRightEdge};

pub(in crate::formatter) struct TypeOutput<'ast> {
    pub(in crate::formatter) pending: Option<ExpressionTail<'ast>>,
    pub(in crate::formatter) right_edge: ExpressionRightEdge,
}

impl<'ast> TypeOutput<'ast> {
    pub(in crate::formatter) fn from_pending(pending: Option<ExpressionTail<'ast>>) -> Self {
        Self {
            pending,
            right_edge: ExpressionRightEdge::Closed,
        }
    }

    pub(in crate::formatter) fn closed() -> Self {
        Self::from_pending(None)
    }

    pub(super) fn copied(node: TsType) -> Self {
        Self {
            pending: None,
            right_edge: ExpressionRightEdge::SourceFenceCandidate(CopiedRawOwner::Type(node)),
        }
    }

    pub(in crate::formatter) fn into_expression(self) -> ExpressionOutput<'ast> {
        ExpressionOutput::local(self.pending, self.right_edge)
    }
}
