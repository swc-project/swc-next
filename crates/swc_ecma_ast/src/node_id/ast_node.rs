use super::{NodeId, sealed::AstNode as SealedAstNode};
use crate::brand::Brand;

/// A generated AST handle. Implementations are restricted to this crate.
pub trait AstNode<B = Brand<'static>>: SealedAstNode {
    fn node_id(self) -> NodeId<B>;

    /// Creates a typed wrapper after the caller has verified the node kind.
    ///
    /// # Safety
    ///
    /// `node_id` must refer to the concrete node type represented by `Self`.
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self
    where
        Self: Sized;
}
