//! Sets of dense ids, such as node and symbol ids.
//!
//! Node and symbol ids index arrays, so a bit per id replaces hashing. Sets
//! grow on insertion, which keeps nodes created during compression valid keys.

use std::marker::PhantomData;

use swc_next_allocator::Idx;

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

    pub(crate) fn extend(&mut self, other: &Self) {
        let mut last = other.words.len();
        while last > 0 && other.words[last - 1] == 0 {
            last -= 1;
        }
        if last == 0 {
            return;
        }
        if self.words.len() < last {
            self.words.resize(last, 0);
        }
        for (word, &other) in self.words[..last].iter_mut().zip(&other.words[..last]) {
            *word |= other;
        }
    }

    /// Fast conservative check: returns `true` when no backing words have been
    /// allocated yet (so the set is guaranteed empty).
    #[inline]
    pub(crate) fn is_known_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// Adds all members present in both `a` and `b`.
    pub(crate) fn extend_intersection(&mut self, a: &Self, b: &Self) {
        let mut last = a.words.len().min(b.words.len());
        while last > 0 && (a.words[last - 1] & b.words[last - 1]) == 0 {
            last -= 1;
        }
        if last == 0 {
            return;
        }
        if self.words.len() < last {
            self.words.resize(last, 0);
        }
        for (dst, (&x, &y)) in self.words[..last]
            .iter_mut()
            .zip(a.words[..last].iter().zip(&b.words[..last]))
        {
            *dst |= x & y;
        }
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

#[cfg(test)]
mod tests {
    use swc_next_ecma_ast::NodeId;

    use super::IdSet;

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

        let mut other = IdSet::default();
        other.insert(NodeId::from_usize(64));
        set.extend(&other);
        let members: Vec<_> = set.iter().map(|id| id.index()).collect();
        assert_eq!(members, [3, 64, 200, 500]);

        let mut inter = IdSet::default();
        inter.insert(NodeId::from_usize(1));
        let mut rhs = IdSet::default();
        rhs.insert(NodeId::from_usize(64));
        rhs.insert(NodeId::from_usize(500));
        rhs.insert(NodeId::from_usize(999));
        inter.extend_intersection(&set, &rhs);
        let inter_members: Vec<_> = inter.iter().map(|id| id.index()).collect();
        assert_eq!(inter_members, [1, 64, 500]);

        assert!(set.remove(NodeId::from_usize(200)));
        assert!(!set.contains(NodeId::from_usize(200)));
        set.clear();
        assert!(set.is_empty());
    }
}
