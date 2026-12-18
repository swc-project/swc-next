//! Sets of dense ids, such as node and symbol ids.
//!
//! Node and symbol ids index arrays, so a bit per id replaces hashing. Sets
//! grow on insertion, which keeps nodes created during compression valid keys.

use std::marker::PhantomData;

use swc_next_allocator::Idx;
use swc_next_ecma_ast::NodeId;

pub(crate) struct IdSet<I> {
    words: Vec<u64>,
    _marker: PhantomData<I>,
}

impl<I> Default for IdSet<I> {
    fn default() -> Self {
        Self {
            words: Vec::new(),
            _marker: PhantomData,
        }
    }
}

impl<I: Idx> IdSet<I> {
    /// Allocates space for ids `0..count` so insertions do not grow the buffer.
    pub(crate) fn with_capacity(count: usize) -> Self {
        Self {
            words: vec![0; count.div_ceil(64)],
            _marker: PhantomData,
        }
    }

    /// Ensures space for ids `0..count` so subsequent insertions do not grow
    /// the buffer, preserving existing members.
    pub(crate) fn grow_to(&mut self, count: usize) {
        let words = count.div_ceil(64);
        if self.words.len() < words {
            self.words.resize(words, 0);
        }
    }

    /// Adds `id`, and returns whether it was absent.
    #[inline]
    pub(crate) fn insert(&mut self, id: I) -> bool {
        let (word, bit) = position(id);
        if let Some(slot) = self.words.get_mut(word) {
            let absent = *slot & bit == 0;
            *slot |= bit;
            return absent;
        }
        self.insert_grow(word, bit)
    }

    #[cold]
    #[inline(never)]
    fn insert_grow(&mut self, word: usize, bit: u64) -> bool {
        let needed = word + 1;
        if word < 4 {
            self.words.resize(needed, 0);
        } else {
            self.words.reserve(needed - self.words.len());
            self.words.resize(self.words.capacity(), 0);
        }
        self.words[word] = bit;
        true
    }

    /// Removes `id`, and returns whether it was present.
    #[inline]
    pub(crate) fn remove(&mut self, id: I) -> bool {
        let (word, bit) = position(id);
        let Some(word) = self.words.get_mut(word) else {
            return false;
        };
        let present = *word & bit != 0;
        *word &= !bit;
        present
    }

    #[inline]
    pub(crate) fn contains(&self, id: I) -> bool {
        let (word, bit) = position(id);
        self.words.get(word).is_some_and(|word| word & bit != 0)
    }

    /// Fast conservative check: returns `true` when no backing words have been
    /// allocated yet (so the set is guaranteed empty).
    #[inline]
    pub(crate) fn is_known_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// Removes all members.
    pub(crate) fn clear(&mut self) {
        self.words.fill(0);
    }

    /// Whether the set has no members.
    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.words.iter().all(|&word| word == 0)
    }

    /// Iterates the members in ascending id order.
    #[inline]
    pub(crate) fn iter(&self) -> IdSetIter<'_, I> {
        IdSetIter {
            words: self.words.iter(),
            word: 0,
            base: 0usize.wrapping_sub(64),
            _marker: PhantomData,
        }
    }
}

pub(crate) struct IdSetIter<'a, I> {
    words: std::slice::Iter<'a, u64>,
    word: u64,
    base: usize,
    _marker: PhantomData<I>,
}

impl<I: Idx> Iterator for IdSetIter<'_, I> {
    type Item = I;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        while self.word == 0 {
            self.word = *self.words.next()?;
            self.base = self.base.wrapping_add(64);
        }
        let bit = self.word.trailing_zeros() as usize;
        self.word &= self.word - 1;
        Some(I::from_usize(self.base + bit))
    }
}

#[inline]
fn position<I: Idx>(id: I) -> (usize, u64) {
    let index = id.index();
    (index / 64, 1 << (index % 64))
}

/// Compact set of `NodeId`s for sparse flags (typically 0 to a few hundred
/// entries).
///
/// Stores 0 or 1 id inline with zero heap allocation, up to `MAX_SMALL` ids
/// in a sorted `Vec<NodeId>` that stays in L1 cache instead of allocating a
/// full-AST bitset, and falls back to a boxed [`IdSet`] for larger sets.
#[derive(Default)]
pub(crate) enum SmallNodeSet {
    #[default]
    Empty,
    One(NodeId),
    Small(Vec<NodeId>),
    Large(Box<IdSet<NodeId>>),
}

impl SmallNodeSet {
    const MAX_SMALL: usize = 64;

    #[inline]
    pub(crate) fn insert(&mut self, id: NodeId) -> bool {
        match self {
            Self::Empty => {
                *self = Self::One(id);
                true
            }
            Self::One(first) => {
                let first = *first;
                if first == id {
                    return false;
                }
                *self = Self::Small(if id < first {
                    vec![id, first]
                } else {
                    vec![first, id]
                });
                true
            }
            Self::Small(ids) => {
                if ids.last().is_none_or(|&last| id > last) {
                    if ids.len() < Self::MAX_SMALL {
                        ids.push(id);
                        return true;
                    }
                    self.promote_and_insert(id)
                } else {
                    match ids.binary_search(&id) {
                        Ok(_) => false,
                        Err(pos) => {
                            if ids.len() < Self::MAX_SMALL {
                                ids.insert(pos, id);
                                true
                            } else {
                                self.promote_and_insert(id)
                            }
                        }
                    }
                }
            }
            Self::Large(set) => set.insert(id),
        }
    }

    #[cold]
    #[inline(never)]
    fn promote_and_insert(&mut self, id: NodeId) -> bool {
        let mut set = IdSet::default();
        if let Self::Small(ids) = self {
            for &existing in ids.iter() {
                set.insert(existing);
            }
        }
        let inserted = set.insert(id);
        *self = Self::Large(Box::new(set));
        inserted
    }

    #[inline]
    pub(crate) fn remove(&mut self, id: NodeId) -> bool {
        match self {
            Self::Empty => false,
            Self::One(first) => {
                if *first == id {
                    *self = Self::Empty;
                    true
                } else {
                    false
                }
            }
            Self::Small(ids) => {
                if let Ok(pos) = ids.binary_search(&id) {
                    ids.remove(pos);
                    true
                } else {
                    false
                }
            }
            Self::Large(set) => set.remove(id),
        }
    }

    #[inline]
    pub(crate) fn contains(&self, id: NodeId) -> bool {
        match self {
            Self::Empty => false,
            Self::One(first) => *first == id,
            Self::Small(ids) => {
                if ids.len() <= 16 {
                    ids.contains(&id)
                } else {
                    ids.binary_search(&id).is_ok()
                }
            }
            Self::Large(set) => set.contains(id),
        }
    }
}

#[cfg(test)]
mod tests {
    use swc_next_ecma_ast::NodeId;

    use super::{IdSet, SmallNodeSet};

    #[test]
    fn membership() {
        let mut set = IdSet::default();
        assert!(set.is_empty());
        assert!(!set.contains(NodeId::from_usize(200)));
        assert!(!set.remove(NodeId::from_usize(200)));

        assert!(set.insert(NodeId::from_usize(200)));
        assert!(!set.insert(NodeId::from_usize(200)));
        assert!(set.insert(NodeId::from_usize(3)));
        assert!(set.insert(NodeId::from_usize(500)));
        assert!(set.contains(NodeId::from_usize(200)));
        assert!(set.contains(NodeId::from_usize(500)));
        assert!(!set.contains(NodeId::from_usize(201)));

        let members: Vec<_> = set.iter().map(|id| id.index()).collect();
        assert_eq!(members, [3, 200, 500]);

        assert!(set.remove(NodeId::from_usize(200)));
        assert!(!set.contains(NodeId::from_usize(200)));
        set.clear();
        assert!(set.is_empty());
    }

    #[test]
    fn small_node_set() {
        let mut set = SmallNodeSet::default();
        assert!(!set.contains(NodeId::from_usize(5)));
        assert!(!set.remove(NodeId::from_usize(5)));

        assert!(set.insert(NodeId::from_usize(10)));
        assert!(!set.insert(NodeId::from_usize(10)));
        assert!(set.contains(NodeId::from_usize(10)));
        assert!(set.remove(NodeId::from_usize(10)));
        assert!(!set.contains(NodeId::from_usize(10)));

        for i in (0..80).rev() {
            assert!(set.insert(NodeId::from_usize(i * 3)));
        }
        assert!(!set.insert(NodeId::from_usize(9)));
        for i in 0..80 {
            assert!(set.contains(NodeId::from_usize(i * 3)));
            assert!(!set.contains(NodeId::from_usize(i * 3 + 1)));
        }
        assert!(set.remove(NodeId::from_usize(12)));
        assert!(!set.contains(NodeId::from_usize(12)));
    }
}
