//! Width-independent bounds for delimiters enclosing a document.

use rustc_hash::{FxHashMap, FxHashSet};

use super::{
    Fragment, Instruction as I,
    transform::{Operation, children, key},
};

#[derive(Clone, Copy, Default)]
struct Runs {
    prefix: usize,
    suffix: usize,
    longest: usize,
    // Longest layout consisting entirely of the requested byte, if any.
    // Only such layouts can connect runs on both sides of this fragment.
    whole: Option<usize>,
    // Suffixes and alignment prefixes can join text outside their scope.
    deferred: usize,
}

impl Runs {
    const EMPTY: Self = Self {
        prefix: 0,
        suffix: 0,
        longest: 0,
        whole: Some(0),
        deferred: 0,
    };

    fn text(text: &str, byte: u8) -> Self {
        // A later trim may remove horizontal whitespace at a Doc boundary.
        let text = text.trim_end_matches([' ', '\t']).as_bytes();
        let prefix = text.iter().take_while(|&&b| b == byte).count();
        let mut suffix = prefix;
        let mut longest = prefix;
        for &b in &text[prefix..] {
            suffix = if b == byte { suffix + 1 } else { 0 };
            longest = longest.max(suffix);
        }
        Self {
            prefix,
            suffix,
            longest,
            whole: (prefix == text.len()).then_some(prefix),
            deferred: 0,
        }
    }

    fn then(self, next: Self) -> Self {
        Self {
            prefix: self
                .prefix
                .max(self.whole.map_or(0, |n| n.saturating_add(next.prefix))),
            suffix: next
                .suffix
                .max(next.whole.map_or(0, |n| n.saturating_add(self.suffix))),
            longest: self
                .longest
                .max(next.longest)
                .max(self.suffix.saturating_add(next.prefix)),
            whole: self.whole.zip(next.whole).map(|(a, b)| a.saturating_add(b)),
            deferred: self.deferred.saturating_add(next.deferred),
        }
    }

    fn either(self, other: Self) -> Self {
        Self {
            prefix: self.prefix.max(other.prefix),
            suffix: self.suffix.max(other.suffix),
            longest: self.longest.max(other.longest),
            whole: self.whole.max(other.whole),
            deferred: self.deferred.max(other.deferred),
        }
    }

    fn maximum(self) -> usize {
        self.longest.saturating_add(self.deferred)
    }
}

// Most guests contain no delimiter at all. Check the actual Doc, including
// synthesized text, before computing adjacency across layout alternatives.
fn contains(root: Fragment<'_>, byte: u8) -> bool {
    let mut visited = FxHashSet::default();
    let mut pending = vec![root];
    while let Some(fragment) = pending.pop() {
        for &element in fragment.elements() {
            let text = match element {
                I::Text { source, .. }
                | I::TextIfBreak { source, .. }
                | I::TextIfFlat { source, .. } => source.as_str(),
                I::StartAlignText(align) => align.source,
                _ => {
                    children(element, Operation::Clean, |child| {
                        if visited.insert(key(child.elements())) {
                            pending.push(child);
                        }
                    });
                    continue;
                }
            };
            if text.as_bytes().contains(&byte) {
                return true;
            }
        }
    }
    false
}

pub(super) fn maximum(root: Fragment<'_>, byte: u8) -> usize {
    if !contains(root, byte) {
        return 0;
    }
    // Visit each shared fragment once, after all of its possible layouts.
    let mut measured = FxHashMap::default();
    let mut pending = vec![(root, false)];
    let mut suffixes = Vec::new();
    while let Some((fragment, ready)) = pending.pop() {
        let id = key(fragment.elements());
        if measured.contains_key(&id) {
            continue;
        }
        if !ready {
            pending.push((fragment, true));
            for &element in fragment.elements() {
                children(element, Operation::Clean, |child| {
                    pending.push((child, false))
                });
            }
            continue;
        }
        let mut runs = Runs::EMPTY;
        for &element in fragment.elements() {
            let part = match element {
                I::Text { source, .. } => Runs::text(source.as_str(), byte),
                I::TextIfBreak { source, .. } | I::TextIfFlat { source, .. } => {
                    Runs::text(source.as_str(), byte).either(Runs::EMPTY)
                }
                I::HardLine
                | I::HardLineOnly
                | I::LiteralLine
                | I::LiteralLineOnly
                | I::LiteralLineAtCurrentIndent => Runs::default(),
                I::StartLineSuffix { .. } => {
                    suffixes.push(runs);
                    runs = Runs::EMPTY;
                    continue;
                }
                I::EndLineSuffix => {
                    let suffix = runs;
                    runs = suffixes.pop().expect("balanced line suffix");
                    // Only the leading run can extend text left on the line.
                    // The rest competes for the maximum, so independent comments
                    // containing punctuation do not add their lengths together.
                    Runs {
                        longest: suffix.longest - suffix.prefix,
                        deferred: suffix.prefix.saturating_add(suffix.deferred),
                        ..Runs::EMPTY
                    }
                }
                I::StartAlignText(align) => Runs {
                    deferred: Runs::text(align.source, byte).longest,
                    ..Runs::EMPTY
                },
                I::Fragment { .. }
                | I::FlatFragment { .. }
                | I::IfBreak(_)
                | I::FlatIfBreak(_)
                | I::CompactGroup(_)
                | I::SourceGroup(_) => {
                    let mut alternatives = Runs::default();
                    children(element, Operation::Clean, |child| {
                        alternatives = alternatives.either(measured[&key(child.elements())]);
                    });
                    alternatives
                }
                _ => continue,
            };
            runs = runs.then(part);
        }
        measured.insert(id, runs);
    }
    measured[&key(root.elements())].maximum()
}
