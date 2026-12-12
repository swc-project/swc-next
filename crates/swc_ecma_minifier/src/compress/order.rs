//! Positions of nodes in the tree, for the analysis to tell whether code
//! holds other code or comes after it.
//!
//! Source spans tell this only for a parsed AST. A transform can give a new
//! node any span, such as the span of the name that a generated reference
//! reads, which then lies in the declaration of the name.

use swc_next_ecma_ast::NodeId;

/// High bit marking an entry in `TreeOrder::starts` as an index into
/// `TreeOrder::containers` rather than a direct leaf pre-order start.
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
/// Only nodes whose extents are queried are written into `starts`, each in a
/// single write (on visit for leaf nodes, and on exit for container nodes).
/// Leaf nodes store their 4-byte `start` directly in `starts` (`end = start + 1`);
/// container nodes store `CONTAINER_BIT | index` pointing into `containers`.
#[derive(Default)]
pub(super) struct TreeOrder {
    starts: Vec<u32>,
    containers: Vec<Extent>,
    /// The last number given.
    last: u32,
}

impl TreeOrder {
    pub(super) fn with_capacity(nodes: usize) -> Self {
        Self {
            starts: vec![0; nodes],
            containers: Vec::with_capacity(nodes >> 5),
            last: 0,
        }
    }

    /// Allocates the next pre-order number without writing to `starts`.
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
        if let Some(slot) = self.starts.get_mut(node.index()) {
            if start < CONTAINER_BIT {
                *slot = start;
            } else {
                let index = self.containers.len() as u32;
                debug_assert!(index < CONTAINER_BIT);
                self.containers.push(Extent {
                    start,
                    end: start + 1,
                });
                *slot = CONTAINER_BIT | index;
            }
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
        if let Some(slot) = self.starts.get_mut(node.index()) {
            if extent.end == start + 1 && start != 0 && start < CONTAINER_BIT {
                *slot = start;
            } else {
                let index = self.containers.len() as u32;
                debug_assert!(index < CONTAINER_BIT);
                self.containers.push(extent);
                *slot = CONTAINER_BIT | index;
            }
        }
        extent
    }

    /// The pre-order start number of `node`, or `0` if unvisited.
    #[inline]
    pub(super) fn start(&self, node: NodeId) -> u32 {
        let raw = self.starts.get(node.index()).copied().unwrap_or(0);
        if raw & CONTAINER_BIT == 0 {
            raw
        } else {
            self.containers[(raw & !CONTAINER_BIT) as usize].start
        }
    }

    #[inline]
    pub(super) fn extent(&self, node: NodeId) -> Extent {
        let raw = self.starts.get(node.index()).copied().unwrap_or(0);
        if raw & CONTAINER_BIT == 0 {
            Extent {
                start: raw,
                end: raw + u32::from(raw != 0),
            }
        } else {
            self.containers[(raw & !CONTAINER_BIT) as usize]
        }
    }
}
