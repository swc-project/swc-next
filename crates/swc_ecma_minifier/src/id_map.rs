//! Maps from ids, such as node and symbol ids.
//!
//! Each `HashMap<K, V>` type compiles its own hash table, which costs more
//! than 1 KB of machine code. `IdMap` hashes all ids as `u32` to an index
//! into a vector of entries, so all value types share one table.

use std::ops::Index;

use rustc_hash::FxHashMap;
use swc_next_allocator::Idx;

#[derive(Clone)]
pub(crate) struct IdMap<K, V> {
    /// The index into `entries` of each id.
    index: FxHashMap<u32, u32>,
    entries: Vec<(K, V)>,
}

impl<K, V> Default for IdMap<K, V> {
    #[inline]
    fn default() -> Self {
        Self {
            index: FxHashMap::default(),
            entries: Vec::new(),
        }
    }
}

#[inline(never)]
fn find(index: &FxHashMap<u32, u32>, id: u32) -> Option<u32> {
    index.get(&id).copied()
}

/// Returns the index of the existing entry, or records `next` for `id`.
#[inline(never)]
fn find_or_insert(index: &mut FxHashMap<u32, u32>, id: u32, next: u32) -> Option<u32> {
    let mut found = None;
    index
        .entry(id)
        .and_modify(|existing| found = Some(*existing))
        .or_insert(next);
    found
}

/// Removes `id`, whose entry is replaced by the last one, that of `last`.
#[inline(never)]
fn remove(index: &mut FxHashMap<u32, u32>, id: u32, last: u32) -> Option<u32> {
    let removed = index.remove(&id)?;
    if last != id {
        index.insert(last, removed);
    }
    Some(removed)
}

impl<K: Idx, V> IdMap<K, V> {
    pub(crate) fn with_capacity(capacity: usize) -> Self {
        Self {
            index: FxHashMap::with_capacity_and_hasher(capacity, Default::default()),
            entries: Vec::with_capacity(capacity),
        }
    }

    pub(crate) fn reserve(&mut self, additional: usize) {
        self.index.reserve(additional);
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
        find(&self.index, id.index() as u32).map(|index| index as usize)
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
        match find_or_insert(&mut self.index, id.index() as u32, next) {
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
        let index = find_or_insert(&mut self.index, id.index() as u32, next).unwrap_or_else(|| {
            self.entries.push((id, value()));
            next
        });
        &mut self.entries[index as usize].1
    }

    pub(crate) fn remove(&mut self, id: &K) -> Option<V> {
        let last = self.entries.last()?.0.index() as u32;
        let removed = remove(&mut self.index, id.index() as u32, last)?;
        Some(self.entries.swap_remove(removed as usize).1)
    }

    pub(crate) fn clear(&mut self) {
        self.index.clear();
        self.entries.clear();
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
}
