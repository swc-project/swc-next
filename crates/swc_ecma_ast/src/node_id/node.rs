use std::{
    cmp::Ordering,
    fmt,
    hash::{Hash, Hasher},
    marker::PhantomData,
    ops::{Add, AddAssign, Sub, SubAssign},
};

use swc_next_allocator::Idx;

use crate::brand::Brand;

/// Branded index identifying a node within an AST.
///
/// Defaults to [`Brand<'static>`] for the unchecked API. Safe scopes
/// instantiate `B` with a fresh invariant [`Brand<'id>`].
#[repr(transparent)]
pub struct NodeId<B = Brand<'static>> {
    raw: u32,
    _brand: PhantomData<fn(B) -> B>,
}

impl<B> Clone for NodeId<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}

impl<B> Copy for NodeId<B> {}

impl<B> PartialEq for NodeId<B> {
    #[inline(always)]
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
}

impl<B> Eq for NodeId<B> {}

impl<B> PartialOrd for NodeId<B> {
    #[inline(always)]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<B> Ord for NodeId<B> {
    #[inline(always)]
    fn cmp(&self, other: &Self) -> Ordering {
        self.raw.cmp(&other.raw)
    }
}

impl<B> Hash for NodeId<B> {
    #[inline(always)]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.raw.hash(state);
    }
}

impl<B> fmt::Debug for NodeId<B> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "NodeId({})", self.raw)
    }
}

impl<B> NodeId<B> {
    #[inline(always)]
    pub(crate) const fn new(raw: u32) -> Self {
        Self {
            raw,
            _brand: PhantomData,
        }
    }

    /// Returns the zero-based node index.
    #[inline(always)]
    pub const fn index(self) -> usize {
        self.raw as usize
    }

    /// Returns the raw `u32` representation.
    #[inline(always)]
    pub const fn raw(self) -> u32 {
        self.raw
    }

    /// Strips the brand, returning a raw [`NodeId`].
    #[inline(always)]
    pub const fn into_raw(self) -> NodeId {
        NodeId::new(self.raw)
    }
}

impl NodeId<Brand<'static>> {
    pub const MAX: usize = (u32::MAX - 1) as usize;

    /// Creates a raw `NodeId` from a `u32` index.
    #[inline(always)]
    pub const fn from_raw(raw: u32) -> Self {
        assert!(raw < u32::MAX, "NodeId index exceeds MAX");
        Self::new(raw)
    }

    /// Creates a raw `NodeId` without bounds checking.
    #[inline(always)]
    pub const fn from_raw_unchecked(raw: u32) -> Self {
        Self::new(raw)
    }

    /// Creates a branded `NodeId` from a `u32` without bounds checking.
    ///
    /// This is used by the Wasm plugin SDK, which transfers raw node indices
    /// between the provider and guest modules.
    ///
    /// # Safety
    ///
    /// `raw` must refer to a node in the AST identified by `B`, and handles
    /// from different ASTs must not be mixed.
    #[doc(hidden)]
    #[inline(always)]
    pub const unsafe fn from_raw_unchecked_for<B>(raw: u32) -> NodeId<B> {
        NodeId::new(raw)
    }

    /// Creates a raw `NodeId` from a `usize` index.
    #[inline(always)]
    pub const fn from_usize(idx: usize) -> Self {
        assert!(idx <= Self::MAX, "NodeId index exceeds MAX");
        Self::new(idx as u32)
    }

    /// Creates a raw `NodeId` from a `usize` without bounds checking.
    #[inline(always)]
    pub const fn from_usize_unchecked(idx: usize) -> Self {
        Self::new(idx as u32)
    }
}

impl Idx for NodeId<Brand<'static>> {
    const MAX: usize = NodeId::MAX;

    #[inline(always)]
    unsafe fn from_usize_unchecked(idx: usize) -> Self {
        Self::new(idx as u32)
    }

    #[inline(always)]
    fn index(self) -> usize {
        self.raw as usize
    }
}

impl fmt::Display for NodeId<Brand<'static>> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.raw.fmt(f)
    }
}

impl From<usize> for NodeId<Brand<'static>> {
    #[inline(always)]
    fn from(idx: usize) -> Self {
        Self::from_usize(idx)
    }
}

impl From<u32> for NodeId<Brand<'static>> {
    #[inline(always)]
    fn from(raw: u32) -> Self {
        Self::from_raw(raw)
    }
}

impl From<NodeId<Brand<'static>>> for usize {
    #[inline(always)]
    fn from(id: NodeId<Brand<'static>>) -> Self {
        id.index()
    }
}

impl From<NodeId<Brand<'static>>> for u32 {
    #[inline(always)]
    fn from(id: NodeId<Brand<'static>>) -> Self {
        id.raw()
    }
}

impl Add<usize> for NodeId<Brand<'static>> {
    type Output = Self;

    #[inline(always)]
    fn add(self, rhs: usize) -> Self::Output {
        Self::from_usize(self.index() + rhs)
    }
}

impl Sub<usize> for NodeId<Brand<'static>> {
    type Output = Self;

    #[inline(always)]
    fn sub(self, rhs: usize) -> Self::Output {
        Self::from_usize(self.index() - rhs)
    }
}

impl AddAssign<usize> for NodeId<Brand<'static>> {
    #[inline(always)]
    fn add_assign(&mut self, rhs: usize) {
        *self = *self + rhs;
    }
}

impl SubAssign<usize> for NodeId<Brand<'static>> {
    #[inline(always)]
    fn sub_assign(&mut self, rhs: usize) {
        *self = *self - rhs;
    }
}
