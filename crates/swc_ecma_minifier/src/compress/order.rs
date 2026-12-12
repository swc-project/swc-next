//! Positions of nodes in the tree, for the analysis to tell whether code
//! holds other code or comes after it.
//!
//! Source spans tell this only for a parsed AST. A transform can give a new
//! node any span, such as the span of the name that a generated reference
//! reads, which then lies in the declaration of the name.

use swc_next_ecma_ast::NodeId;

/// The extent of a node in a pre-order numbering of the tree: `start` is the
/// number of the node, and `end` is one past the number of its last
/// descendant. The extent of a node holds the extents of its descendants,
/// and code after a node starts at or after its end.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Extent {
    pub(super) start: u32,
    pub(super) end: u32,
}

impl Extent {
    /// Whether `inner` is within `self`.
    pub(super) fn contains(self, inner: Self) -> bool {
        self.start <= inner.start && inner.end <= self.end
    }
}

/// The extents of the queried nodes of a tree, by node. Numbers start at 1, so
/// a node that the numbering did not visit, such as a node that a transform
/// detached, has the empty extent at 0: no other extent holds it, and it comes
/// before all code.
///
/// Only nodes whose extents are queried are written into `extents`, each in a
/// single write (on visit for leaf nodes, and on exit for container nodes).
#[derive(Default)]
pub(super) struct TreeOrder {
    /// `[start, end]` by node. A zeroed array of integers is allocated
    /// zero-initialized, without a fill pass over every node.
    extents: Vec<[u32; 2]>,
    /// The last number given.
    last: u32,
}

impl TreeOrder {
    pub(super) fn with_capacity(nodes: usize) -> Self {
        Self {
            extents: vec![[0; 2]; nodes],
            last: 0,
        }
    }

    /// Allocates the next pre-order number without writing to `extents`.
    #[inline]
    pub(super) fn tick(&mut self) -> u32 {
        self.last += 1;
        self.last
    }

    /// One past the last pre-order number given.
    #[inline]
    pub(super) fn end(&self) -> u32 {
        self.last + 1
    }

    /// Numbers a leaf `node` with no numbered descendants in a single write.
    #[inline]
    pub(super) fn leaf(&mut self, node: NodeId) {
        let start = self.tick();
        if let Some(slot) = self.extents.get_mut(node.index()) {
            *slot = [start, start + 1];
        }
    }

    /// Records and returns the completed extent of a container `node` entered
    /// at `start` (from [`Self::tick`]) after its descendants have been walked.
    #[inline]
    pub(super) fn finish(&mut self, node: NodeId, start: u32) -> Extent {
        let extent = Extent {
            start,
            end: self.last + 1,
        };
        if let Some(slot) = self.extents.get_mut(node.index()) {
            *slot = [extent.start, extent.end];
        }
        extent
    }

    #[inline]
    pub(super) fn extent(&self, node: NodeId) -> Extent {
        match self.extents.get(node.index()) {
            Some(&[start, end]) => Extent { start, end },
            None => Extent::default(),
        }
    }
}
