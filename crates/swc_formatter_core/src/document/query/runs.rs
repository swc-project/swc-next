//! Bound delimiter runs before choosing a layout. Joining and taking the
//! envelope of candidate layouts both operate on constant-size summaries.

use rustc_hash::FxHashMap;

use super::{Fragment, I, Operation, children, key};

#[derive(Clone, Copy, Default)]
struct Runs {
    first: usize,
    last: usize,
    longest: usize,
    // Longest expansion consisting entirely of the marker, including empty.
    through: Option<usize>,
    // Alignment prefixes and line suffixes may be emitted beside other text.
    deferred: usize,
}

impl Runs {
    const EMPTY: Self = Self::only(0);

    const fn only(count: usize) -> Self {
        Self {
            first: count,
            last: count,
            longest: count,
            through: Some(count),
            deferred: 0,
        }
    }

    fn text(text: &str, marker: u8) -> Self {
        let bytes = text.as_bytes();
        let first = bytes.iter().take_while(|&&b| b == marker).count();
        if first == bytes.len() {
            return Self::only(first);
        }
        let mut last = 0;
        let mut longest = first;
        for &byte in &bytes[first + 1..] {
            last = if byte == marker { last + 1 } else { 0 };
            longest = longest.max(last);
        }
        Self {
            first,
            last,
            longest,
            ..Self::default()
        }
    }

    fn either(self, other: Self) -> Self {
        Self {
            first: self.first.max(other.first),
            last: self.last.max(other.last),
            longest: self.longest.max(other.longest),
            through: self.through.max(other.through),
            deferred: self.deferred.max(other.deferred),
        }
    }

    fn then(self, next: Self) -> Self {
        let extend = |run: usize, full: Option<usize>, tail| {
            full.map_or(run, |n| run.max(n.saturating_add(tail)))
        };
        Self {
            first: extend(self.first, self.through, next.first),
            last: extend(next.last, next.through, self.last),
            longest: self
                .longest
                .max(next.longest)
                .max(self.last.saturating_add(next.first)),
            through: self
                .through
                .zip(next.through)
                .map(|(a, b)| a.saturating_add(b)),
            deferred: self.deferred.saturating_add(next.deferred),
        }
    }

    // Only the exposed edge can extend the surrounding text. Interior runs
    // still need to fit even when this prefix or suffix starts its own line.
    fn outside(self, exposed: usize) -> Self {
        Self {
            longest: self.longest.saturating_sub(exposed),
            deferred: self.deferred.saturating_add(exposed),
            ..Self::EMPTY
        }
    }

    fn bound(self) -> usize {
        self.longest.saturating_add(self.deferred)
    }
}

fn trimmed_text(text: &str, trims: bool) -> &str {
    if trims {
        text.trim_end_matches([' ', '\t'])
    } else {
        text
    }
}

pub(in super::super) fn maximum(root: Fragment<'_>, marker: u8) -> usize {
    let mut summaries = FxHashMap::default();
    let mut pending = vec![(root, false)];
    let mut scopes = Vec::new();
    let trims = super::any(root, |i| matches!(i, I::Trim));
    while let Some((part, ready)) = pending.pop() {
        let id = key(part.elements());
        if summaries.contains_key(&id) {
            continue;
        }
        if !ready {
            pending.push((part, true));
            for &item in part.elements() {
                children(item, Operation::Clean, |child| pending.push((child, false)));
            }
            continue;
        }
        let mut runs = Runs::EMPTY;
        for (index, &item) in part.elements().iter().enumerate() {
            let current = match item {
                I::Text { source, .. }
                | I::TextIfFlat { source, .. }
                | I::TextIfBreak { source, .. } => {
                    let text = trimmed_text(source.as_str(), trims);
                    let value = Runs::text(text, marker);
                    if matches!(item, I::Text { .. }) {
                        value
                    } else {
                        value.either(Runs::EMPTY)
                    }
                }
                I::HardLine
                | I::HardLineOnly
                | I::LiteralLine
                | I::LiteralLineOnly
                | I::LiteralLineAtCurrentIndent => Runs::default(),
                I::NormalLine
                | I::NormalLiteralLine
                | I::IndentedLineGroup(_)
                | I::IndentPadding(_)
                    if !trims =>
                {
                    Runs::default()
                }
                I::StartAlignText(prefix) => {
                    // Trim can expose the end of a pending prefix before the next text.
                    let runs = Runs::text(trimmed_text(prefix.source, trims), marker);
                    runs.outside(runs.last)
                }
                I::StartIndentIfBreak { end_offset, .. } | I::StartLineSuffix { end_offset } => {
                    // A missing group binding can omit the whole indent scope.
                    scopes.push((index + end_offset as usize, runs));
                    runs = Runs::EMPTY;
                    continue;
                }
                I::EndIndent | I::EndLineSuffix
                    if scopes.last().is_some_and(|&(end, _)| end == index) =>
                {
                    let inner = runs;
                    runs = scopes.pop().unwrap().1;
                    if matches!(item, I::EndLineSuffix) {
                        inner.outside(inner.first)
                    } else {
                        inner.either(Runs::EMPTY)
                    }
                }
                _ => {
                    // A named conditional with no binding can omit both arms.
                    let mut alternatives = match item {
                        I::Conditional(c) | I::FlatConditional(c) if c.test.is_named() => {
                            Some(Runs::EMPTY)
                        }
                        _ => None,
                    };
                    children(item, Operation::Clean, |child| {
                        let child: Runs = summaries[&key(child.elements())];
                        alternatives =
                            Some(alternatives.map_or(child, |prior| child.either(prior)));
                    });
                    let Some(value) = alternatives else { continue };
                    value
                }
            };
            runs = runs.then(current);
        }
        debug_assert!(scopes.is_empty());
        summaries.insert(id, runs);
    }
    summaries[&key(root.elements())].bound()
}
