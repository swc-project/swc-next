use super::sealed::AstNode as SealedAstNode;

swc_next_allocator::define_index_type! {
    #[repr(transparent)]
    pub struct NodeId = u32;
    MAX_INDEX = (u32::MAX - 1) as usize;
}

/// A generated AST handle. Implementations are restricted to this crate.
pub trait AstNode: SealedAstNode {
    fn node_id(self) -> NodeId;

    /// Creates a typed wrapper after the caller has verified the node kind.
    ///
    /// # Safety
    ///
    /// `node_id` must refer to the concrete node type represented by `Self`.
    unsafe fn from_node_id_unchecked(node_id: NodeId) -> Self
    where
        Self: Sized;
}
