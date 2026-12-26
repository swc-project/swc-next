//! Positions of nodes in the tree, for the analysis to tell whether code
//! holds other code or comes after it.
//!
//! Source spans tell this only for a parsed AST. A transform can give a new
//! node any span, such as the span of the name that a generated reference
//! reads, which then lies in the declaration of the name.

use swc_next_ecma_ast::NodeId;

/// High bit marking an entry in `TreeOrder::data` as an offset into the
/// container tail of `TreeOrder::data` rather than a direct leaf start.
const CONTAINER_BIT: u32 = 1 << 31;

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
    #[inline]
    pub(super) fn contains(self, inner: Self) -> bool {
        self.start <= inner.start && inner.end <= self.end
    }

    /// Whether a node starting at `start` lies within `self`.
    #[inline]
    pub(super) fn contains_start(self, start: u32) -> bool {
        self.start <= start && start < self.end
    }
}

/// The extents of the queried nodes of a tree, by node. Numbers start at 1, so
/// a node that the numbering did not visit, such as a node that a transform
/// detached, has the empty extent at 0: no other extent holds it, and it comes
/// before all code.
///
/// Only nodes whose extents are queried are written into `data[..node_count]`,
/// each in a single write (on visit for leaf nodes, and on exit for container
/// nodes). Leaf nodes store their 4-byte `start` directly (`end = start + 1`);
/// container nodes store `CONTAINER_BIT | offset` pointing to `[start, end]`
/// stored in `data[node_count..]`, keeping all storage in a single allocation.
#[derive(Default)]
pub(super) struct TreeOrder {
    data: Vec<u32>,
    node_count: u32,
    /// The last number given.
    last: u32,
}

impl TreeOrder {
    pub(super) fn with_capacity(nodes: usize) -> Self {
        if nodes == 0 {
            return Self::default();
        }
        // Non-complex `FormalParameters` and `FunctionBody` nodes are not
        // recorded in `TreeOrder`, so roughly `nodes / 16` containers suffice.
        let extra = if nodes < 64 { 8 } else { (nodes >> 4) * 2 };
        let mut data = vec![0; nodes + extra];
        data.truncate(nodes);
        Self {
            data,
            node_count: u32::try_from(nodes).unwrap_or(u32::MAX),
            last: 0,
        }
    }

    /// Allocates the next pre-order number without writing to `data`.
    #[inline(always)]
    pub(super) fn tick(&mut self) -> u32 {
        self.last += 1;
        self.last
    }

    /// One past the last pre-order number given.
    #[inline(always)]
    pub(super) fn end(&self) -> u32 {
        self.last + 1
    }

    /// Numbers a leaf `node` with no numbered descendants in a single write.
    ///
    /// Called only while scanning the immutable AST that sized `self`, so
    /// `node.index() < self.node_count <= self.data.len()`.
    #[inline(always)]
    pub(super) fn leaf(&mut self, node: NodeId) {
        let start = self.tick();
        let index = node.index();
        debug_assert!(index < self.node_count as usize);
        if let Some(slot) = self.data.get_mut(index) {
            if start < CONTAINER_BIT {
                *slot = start;
            } else {
                self.record_leaf_overflow(index, start);
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn record_leaf_overflow(&mut self, index: usize, start: u32) {
        let encoded = self.push_container(Extent {
            start,
            end: start + 1,
        });
        if let Some(slot) = self.data.get_mut(index) {
            *slot = encoded;
        }
    }

    /// Records and returns the completed extent of a container `node` entered
    /// at `start` (from [`Self::tick`]) after its descendants have been walked.
    #[inline(never)]
    pub(super) fn finish(&mut self, node: NodeId, start: u32) -> Extent {
        let extent = Extent {
            start,
            end: self.last + 1,
        };
        let index = node.index();
        debug_assert!(index < self.node_count as usize);
        if index < self.node_count as usize {
            let encoded = if extent.end == start + 1 && start.wrapping_sub(1) < CONTAINER_BIT - 1 {
                start
            } else {
                self.push_container(extent)
            };
            if let Some(slot) = self.data.get_mut(index) {
                *slot = encoded;
            }
        }
        extent
    }

    #[inline]
    fn push_container(&mut self, extent: Extent) -> u32 {
        let offset = self.data.len() as u32;
        debug_assert!(offset < CONTAINER_BIT);
        self.data.reserve(2);
        self.data.push(extent.start);
        self.data.push(extent.end);
        CONTAINER_BIT | offset
    }

    #[inline]
    fn container(&self, raw: u32) -> Extent {
        let offset = (raw & !CONTAINER_BIT) as usize;
        if let Some(&[start, end]) = self.data.get(offset..offset + 2) {
            Extent { start, end }
        } else {
            Extent::default()
        }
    }

    /// Dense slice of raw pre-order entries for nodes `0..node_count`.
    #[inline]
    pub(super) fn node_starts(&self) -> &[u32] {
        &self.data[..self.node_count as usize]
    }

    /// Resolves a raw entry read from [`Self::node_starts`] to its pre-order
    /// start number.
    #[inline]
    pub(super) fn resolve_start(&self, raw: u32) -> u32 {
        if raw & CONTAINER_BIT == 0 {
            raw
        } else {
            self.container_start(raw)
        }
    }

    /// The pre-order start number of `node`, or `0` if unvisited.
    #[inline]
    pub(super) fn start(&self, node: NodeId) -> u32 {
        let raw = self.node_starts().get(node.index()).copied().unwrap_or(0);
        self.resolve_start(raw)
    }

    #[cold]
    #[inline(never)]
    fn container_start(&self, raw: u32) -> u32 {
        self.data
            .get((raw & !CONTAINER_BIT) as usize)
            .copied()
            .unwrap_or(0)
    }

    #[inline]
    pub(super) fn extent(&self, node: NodeId) -> Extent {
        let index = node.index();
        let raw = if index < self.node_count as usize {
            self.data.get(index).copied().unwrap_or(0)
        } else {
            0
        };
        if raw & CONTAINER_BIT == 0 {
            Extent {
                start: raw,
                end: raw + u32::from(raw != 0),
            }
        } else {
            self.container(raw)
        }
    }
}
