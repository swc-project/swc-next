//! Maps from ids, such as node and symbol ids.
//!
//! Each `HashMap<K, V>` type compiles its own hash table, which costs more
//! than 1 KB of machine code. `IdMap` maps all ids as `u32` to an index into a
//! vector of entries, so all value types share one table.

use std::ops::Index;

use swc_next_allocator::Idx;

#[derive(Clone)]
pub(crate) struct IdMap<K, V> {
    /// An open-addressing table with linear probing. Its length is zero or a
    /// power of two, and at least half of its slots are empty. An empty slot
    /// is zero. Another slot has an id in the high half, and one plus the
    /// index of its entry in the low half.
    slots: Vec<u64>,
    entries: Vec<(K, V)>,
}

impl<K, V> Default for IdMap<K, V> {
    #[inline]
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            entries: Vec::new(),
        }
    }
}

#[inline]
fn slot(id: u32, index: u32) -> u64 {
    u64::from(id) << 32 | u64::from(index + 1)
}

/// The first slot to probe for `id`.
#[inline]
fn home(slots: &[u64], id: u32) -> usize {
    (u64::from(id).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32) as usize & (slots.len() - 1)
}

/// Returns the slot of `id`, or the empty slot where it belongs.
#[inline]
fn probe(slots: &[u64], id: u32) -> usize {
    // This also removes the bounds checks from the loop.
    assert!(!slots.is_empty());
    let mut at = home(slots, id);
    while slots[at] != 0 && (slots[at] >> 32) as u32 != id {
        at = (at + 1) & (slots.len() - 1);
    }
    at
}

#[inline(never)]
fn find(slots: &[u64], id: u32) -> Option<u32> {
    (slots[probe(slots, id)] as u32).checked_sub(1)
}

/// Returns the index of the existing entry, or records `next`, the number of
/// entries, for `id`.
#[inline(never)]
fn find_or_insert(slots: &mut Vec<u64>, id: u32, next: u32) -> Option<u32> {
    if next as usize >= slots.len() / 2 {
        resize(slots, next as usize + 1);
    }
    let at = probe(slots, id);
    let found = (slots[at] as u32).checked_sub(1);
    if found.is_none() {
        slots[at] = slot(id, next);
    }
    found
}

/// Makes space for `count` entries.
#[cold]
#[inline(never)]
fn resize(slots: &mut Vec<u64>, count: usize) {
    let length = (count * 2).next_power_of_two().max(8);
    if length <= slots.len() {
        return;
    }
    let old = std::mem::replace(slots, vec![0; length]);
    for slot in old {
        if slot != 0 {
            let at = probe(slots, (slot >> 32) as u32);
            slots[at] = slot;
        }
    }
}

/// Removes `id`, whose entry is replaced by the last one, that of `last`.
#[inline(never)]
fn remove(slots: &mut [u64], id: u32, last: u32) -> Option<u32> {
    let mut hole = probe(slots, id);
    let removed = (slots[hole] as u32).checked_sub(1)?;
    let moved = probe(slots, last);
    slots[moved] = slot(last, removed);
    // Move back the later slots that probing no longer reaches past the hole.
    let mask = slots.len() - 1;
    let mut at = (hole + 1) & mask;
    while slots[at] != 0 {
        let start = home(slots, (slots[at] >> 32) as u32);
        if at.wrapping_sub(start) & mask >= at.wrapping_sub(hole) & mask {
            slots[hole] = slots[at];
            hole = at;
        }
        at = (at + 1) & mask;
    }
    slots[hole] = 0;
    Some(removed)
}

impl<K: Idx, V> IdMap<K, V> {
    pub(crate) fn with_capacity(capacity: usize) -> Self {
        let mut map = Self::default();
        map.reserve(capacity);
        map
    }

    pub(crate) fn reserve(&mut self, additional: usize) {
        if additional != 0 {
            resize(&mut self.slots, self.entries.len() + additional);
        }
        self.entries.reserve(additional);
    }

    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[inline]
    fn position(&self, id: K) -> Option<usize> {
        if self.entries.is_empty() {
            return None;
        }
        find(&self.slots, id.index() as u32).map(|index| index as usize)
    }

    #[inline]
    pub(crate) fn contains_key(&self, id: &K) -> bool {
        self.position(*id).is_some()
    }

    #[inline]
    pub(crate) fn get(&self, id: &K) -> Option<&V> {
        self.position(*id).map(|index| &self.entries[index].1)
    }

    #[inline]
    pub(crate) fn get_mut(&mut self, id: &K) -> Option<&mut V> {
        self.position(*id).map(|index| &mut self.entries[index].1)
    }

    /// Sets the value of `id`, and returns the previous one.
    pub(crate) fn insert(&mut self, id: K, value: V) -> Option<V> {
        let next = self.entries.len() as u32;
        match find_or_insert(&mut self.slots, id.index() as u32, next) {
            Some(index) => {
                let entry = &mut self.entries[index as usize].1;
                Some(std::mem::replace(entry, value))
            }
            None => {
                self.entries.push((id, value));
                None
            }
        }
    }

    /// Returns the value of `id`, which is set to `value()` when it is absent.
    #[inline]
    pub(crate) fn get_or_insert_with(&mut self, id: K, value: impl FnOnce() -> V) -> &mut V {
        let next = self.entries.len() as u32;
        let index = find_or_insert(&mut self.slots, id.index() as u32, next).unwrap_or_else(|| {
            self.entries.push((id, value()));
            next
        });
        &mut self.entries[index as usize].1
    }

    pub(crate) fn remove(&mut self, id: &K) -> Option<V> {
        let last = self.entries.last()?.0.index() as u32;
        let removed = remove(&mut self.slots, id.index() as u32, last)?;
        Some(self.entries.swap_remove(removed as usize).1)
    }

    pub(crate) fn clear(&mut self) {
        if !self.entries.is_empty() {
            self.slots.fill(0);
            self.entries.clear();
        }
    }

    /// Iterates the entries in insertion order, unless one was removed.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.entries.iter().map(|(id, value)| (id, value))
    }

    /// Iterates the ids in the order of `iter`.
    pub(crate) fn keys(&self) -> impl Iterator<Item = &K> {
        self.entries.iter().map(|(id, _)| id)
    }
}

impl<K: Idx, V> Index<&K> for IdMap<K, V> {
    type Output = V;

    #[inline]
    fn index(&self, id: &K) -> &V {
        self.get(id).expect("id is in the map")
    }
}

impl<K, V> IntoIterator for IdMap<K, V> {
    type Item = (K, V);
    type IntoIter = std::vec::IntoIter<(K, V)>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.into_iter()
    }
}

impl<K: Idx, V> Extend<(K, V)> for IdMap<K, V> {
    fn extend<T: IntoIterator<Item = (K, V)>>(&mut self, entries: T) {
        for (id, value) in entries {
            self.insert(id, value);
        }
    }
}

#[cfg(test)]
mod tests {
    use swc_next_ecma_ast::NodeId;

    use super::IdMap;

    #[test]
    fn entries() {
        let [a, b, c] = [1, 2, 3].map(NodeId::from_raw);
        let mut map = IdMap::default();

        assert_eq!(map.insert(a, "a"), None);
        assert_eq!(map.insert(a, "A"), Some("a"));
        assert_eq!(*map.get_or_insert_with(b, || "b"), "b");
        assert_eq!(*map.get_or_insert_with(b, || "B"), "b");
        assert_eq!(map.insert(c, "c"), None);

        // The last entry takes the place of the removed one.
        assert_eq!(map.remove(&a), Some("A"));
        assert_eq!(map.remove(&a), None);
        assert_eq!(map.get(&c), Some(&"c"));
        assert_eq!(map.remove(&c), Some("c"));
        assert_eq!(map.into_iter().collect::<Vec<_>>(), [(b, "b")]);
    }

    #[test]
    fn growth_and_removal() {
        let ids = || (1..500).map(|id| NodeId::from_raw(id * 7));
        let mut map = IdMap::default();
        map.extend(ids().map(|id| (id, id)));
        assert_eq!(map.len(), 499);

        for removed in ids().step_by(2) {
            assert_eq!(map.remove(&removed), Some(removed));
        }

        for (index, id) in ids().enumerate() {
            assert_eq!(map.get(&id).copied(), (index % 2 == 1).then_some(id));
        }

        map.clear();
        assert!(ids().all(|id| !map.contains_key(&id)));
    }
}
