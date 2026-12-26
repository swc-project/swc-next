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

/// Bit 30 on leaf entries marking an `IdentifierReference` in a non-escaping
/// position for `collapse::Builder` and builtin global checks (an unwritten
/// member object, a call or `new` callee, a `typeof` operand, or a binary
/// operand). Stored inline in `TreeOrder::data` so recording it shares the
/// single leaf store with zero extra allocation or memory traffic.
const SAFE_GLOBAL_BIT: u32 = 1 << 30;

/// Mask extracting the 30-bit pre-order start number from a leaf entry.
const LEAF_START_MASK: u32 = SAFE_GLOBAL_BIT - 1;

/// Upper bound on `node_count` so every pre-order tick fits below
/// `SAFE_GLOBAL_BIT` and every container offset fits below `CONTAINER_BIT`.
const MAX_NODES: usize = (SAFE_GLOBAL_BIT as usize) / 2;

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
        assert!(nodes < MAX_NODES, "AST node count exceeds TreeOrder limit");
        // Non-complex `FormalParameters` and `FunctionBody` nodes are not
        // recorded in `TreeOrder`, so roughly `nodes / 16` containers suffice.
        let extra = if nodes < 64 { 8 } else { (nodes >> 4) * 2 };
        let mut data = vec![0; nodes + extra];
        data.truncate(nodes);
        Self {
            data,
            node_count: nodes as u32,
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
        debug_assert!(start < SAFE_GLOBAL_BIT);
        // SAFETY: `self.data` is initialized with `self.node_count` slots and
        // only ever grows; `scan` visits only nodes belonging to that AST.
        unsafe {
            *self.data.get_unchecked_mut(index) = start;
        }
    }

    /// Numbers a leaf `node` and records it as a safe (non-escaping) global
    /// read in the same single write.
    #[inline(always)]
    pub(super) fn leaf_safe(&mut self, node: NodeId) {
        let start = self.tick();
        let index = node.index();
        debug_assert!(index < self.node_count as usize);
        debug_assert!(start < SAFE_GLOBAL_BIT);
        // SAFETY: `self.data` is initialized with `self.node_count` slots and
        // only ever grows; `scan` visits only nodes belonging to that AST.
        unsafe {
            *self.data.get_unchecked_mut(index) = start | SAFE_GLOBAL_BIT;
        }
    }

    /// Marks an already-numbered leaf `node` as a safe global read.
    #[inline]
    pub(super) fn mark_safe(&mut self, node: NodeId) {
        let index = node.index();
        debug_assert!(index < self.node_count as usize);
        // SAFETY: `index < self.node_count <= self.data.len()`.
        let slot = unsafe { self.data.get_unchecked_mut(index) };
        debug_assert!(*slot != 0 && *slot & CONTAINER_BIT == 0);
        *slot |= SAFE_GLOBAL_BIT;
    }

    /// Clears the safe-global marker on `node` (e.g. when a member object is
    /// written or deleted through a property).
    #[inline]
    pub(super) fn clear_safe(&mut self, node: NodeId) {
        let index = node.index();
        debug_assert!(index < self.node_count as usize);
        // SAFETY: `index < self.node_count <= self.data.len()`.
        let slot = unsafe { self.data.get_unchecked_mut(index) };
        if *slot & CONTAINER_BIT == 0 {
            *slot &= !SAFE_GLOBAL_BIT;
        }
    }

    /// Whether `node` was visited as a leaf in a non-escaping position for
    /// global stability checks.
    #[inline]
    pub(super) fn is_safe_global(&self, node: NodeId) -> bool {
        let index = node.index();
        if index < self.node_count as usize {
            // SAFETY: `index < self.node_count <= self.data.len()`.
            let raw = unsafe { *self.data.get_unchecked(index) };
            (raw & (CONTAINER_BIT | SAFE_GLOBAL_BIT)) == SAFE_GLOBAL_BIT
        } else {
            false
        }
    }

    /// Records and returns the completed extent of a container `node` entered
    /// at `start` (from [`Self::tick`]) after its descendants have been walked.
    #[inline]
    pub(super) fn finish(&mut self, node: NodeId, start: u32) -> Extent {
        let end = self.last + 1;
        let extent = Extent { start, end };
        let index = node.index();
        debug_assert!(index < self.node_count as usize);
        debug_assert!(start < SAFE_GLOBAL_BIT);
        let encoded = if end == start + 1 {
            start
        } else {
            self.push_container(extent)
        };
        // SAFETY: `index < self.node_count <= self.data.len()`.
        unsafe {
            *self.data.get_unchecked_mut(index) = encoded;
        }
        extent
    }

    #[inline(always)]
    fn push_container(&mut self, extent: Extent) -> u32 {
        let len = self.data.len();
        if self.data.capacity() - len < 2 {
            self.grow_container();
        }
        let offset = len as u32;
        debug_assert!(offset < CONTAINER_BIT);
        // SAFETY: `self.data.capacity() >= len + 2` after the check above.
        unsafe {
            let ptr = self.data.as_mut_ptr().add(len);
            ptr.write(extent.start);
            ptr.add(1).write(extent.end);
            self.data.set_len(len + 2);
        }
        CONTAINER_BIT | offset
    }

    #[cold]
    #[inline(never)]
    fn grow_container(&mut self) {
        self.data.reserve(2);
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
            raw & LEAF_START_MASK
        } else {
            self.container_start(raw)
        }
    }

    /// The pre-order start number of `node`, or `0` if unvisited.
    #[inline]
    pub(super) fn start(&self, node: NodeId) -> u32 {
        let index = node.index();
        let raw = if index < self.node_count as usize {
            // SAFETY: `index < self.node_count <= self.data.len()`.
            unsafe { *self.data.get_unchecked(index) }
        } else {
            0
        };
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
            // SAFETY: `index < self.node_count <= self.data.len()`.
            unsafe { *self.data.get_unchecked(index) }
        } else {
            0
        };
        if raw & CONTAINER_BIT == 0 {
            let start = raw & LEAF_START_MASK;
            Extent {
                start,
                end: start + u32::from(start != 0),
            }
        } else {
            self.container(raw)
        }
    }
}
