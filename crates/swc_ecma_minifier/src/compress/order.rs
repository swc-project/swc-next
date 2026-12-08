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

/// The extents of the nodes of a tree, by node. Numbers start at 1, so a
/// node that the numbering did not visit, such as a node that a transform
/// detached, has the empty extent at 0: no other extent holds it, and it
/// comes before all code.
#[derive(Default)]
pub(super) struct TreeOrder {
    extents: Vec<Extent>,
    /// The last number given.
    last: u32,
}

impl TreeOrder {
    pub(super) fn with_capacity(nodes: usize) -> Self {
        Self {
            extents: vec![Extent::default(); nodes],
            last: 0,
        }
    }

    /// Numbers `node`, which the walk enters before its descendants.
    pub(super) fn enter(&mut self, node: NodeId) {
        self.last += 1;
        let start = self.last;
        self.slot(node).start = start;
    }

    /// Ends the extent of `node`, which the walk leaves after its
    /// descendants.
    pub(super) fn leave(&mut self, node: NodeId) {
        let end = self.last + 1;
        self.slot(node).end = end;
    }

    pub(super) fn extent(&self, node: NodeId) -> Extent {
        self.extents.get(node.index()).copied().unwrap_or_default()
    }

    fn slot(&mut self, node: NodeId) -> &mut Extent {
        let index = node.index();
        if index >= self.extents.len() {
            self.extents.resize(index + 1, Extent::default());
        }
        &mut self.extents[index]
    }
}
