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

    // A mandatory separator blocks the suffix and any through path.
    fn separate(&mut self) {
        self.last = 0;
        self.through = None;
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

fn contains_marker(bytes: &[u8], marker: u8) -> bool {
    // Punctuation often occupies a text instruction of its own.
    match bytes {
        [byte] => *byte == marker,
        _ => bytes.contains(&marker),
    }
}

fn is_separator(item: I<'_>, trims: bool) -> bool {
    match item {
        I::HardLine
        | I::HardLineOnly
        | I::LiteralLine
        | I::LiteralLineOnly
        | I::LiteralLineAtCurrentIndent => true,
        I::NormalLine | I::NormalLiteralLine | I::IndentedLineGroup(_) | I::IndentPadding(_) => {
            !trims
        }
        _ => false,
    }
}

fn has_separator<'a>(
    items: impl Iterator<Item = &'a I<'a>>,
    left: bool,
    marker: u8,
    trims: bool,
) -> bool {
    for &item in items {
        match item {
            I::Text { source, .. } => {
                let bytes = trimmed_text(source.as_str(), trims).as_bytes();
                let edge = if left { bytes.last() } else { bytes.first() };
                return edge.is_some_and(|&b| b != marker);
            }
            I::StartGroup { .. }
            | I::StartGroupWithFlatWidth { .. }
            | I::EndGroup(_)
            | I::StartIndent
            | I::SoftLine
            | I::SoftLineIfGroupBreaks(_)
            | I::BreakParent => {}
            // An optional indent may disappear. Look out of it, never into it.
            I::StartIndentIfBreak { .. } if left => {}
            I::EndIndent if !left => {}
            _ => return is_separator(item, trims),
        }
    }
    false
}

// Each neighboring gap can be inspected at most once from either side.
// Stop at fragment and suffix boundaries, where a run can extend elsewhere.
fn local_run(
    elements: &[I<'_>],
    index: usize,
    text: &str,
    marker: u8,
    trims: bool,
) -> Option<usize> {
    let text = trimmed_text(text, trims);
    let bytes = text.as_bytes();
    if bytes.first() == Some(&marker)
        && !has_separator(elements[..index].iter().rev(), true, marker, trims)
    {
        return None;
    }
    if bytes.last() == Some(&marker)
        && !has_separator(elements[index + 1..].iter(), false, marker, trims)
    {
        return None;
    }
    Some(Runs::text(text, marker).longest)
}

pub(in super::super) fn maximum(root: Fragment<'_>, marker: u8) -> usize {
    // A trim requires extended printing unless it is hidden in a retained
    // source group's unused first state. The query visits those states too.
    let may_trim = root.extended_print() || root.has_source_groups();
    // If every run stops inside its fragment, taking the local maximum
    // works even for repeated references. Only exposed edges need the DAG
    // reduction below, including deferred alignment prefixes.
    let mut longest = 0;
    let may_join = super::any_leaf(root, |elements, index, item| {
        let text = match *item {
            I::Text { source, .. }
            | I::TextIfFlat { source, .. }
            | I::TextIfBreak { source, .. } => source.as_str(),
            I::StartAlignText(prefix) => return contains_marker(prefix.source.as_bytes(), marker),
            _ => return false,
        };
        if !contains_marker(text.as_bytes(), marker) {
            return false;
        }
        let Some(length) = local_run(elements, index, text, marker, may_trim) else {
            return true;
        };
        longest = longest.max(length);
        false
    });
    if !may_join {
        return longest;
    }
    reduce(root, may_trim, |text| {
        contains_marker(text.as_bytes(), marker).then(|| Runs::text(text, marker))
    })
}

pub(in super::super) fn may_join(root: Fragment<'_>, left: u8, right: u8) -> bool {
    let may_trim = root.extended_print() || root.has_source_groups();
    if !super::any_text(root, |text| {
        trimmed_text(text, may_trim).as_bytes().last() == Some(&left)
    }) {
        return false;
    }
    // Each exposed edge contributes one. Only an empty fragment can
    // pass through both edges; a bound of two allows the pair to form.
    reduce(root, may_trim, |text| {
        let bytes = text.as_bytes();
        let first = usize::from(bytes.first() == Some(&right));
        let last = usize::from(bytes.last() == Some(&left));
        let longest = first.max(last);
        (longest > 0).then_some(Runs {
            first,
            last,
            longest,
            ..Runs::default()
        })
    }) >= 2
}

fn reduce(root: Fragment<'_>, may_trim: bool, measure: impl Fn(&str) -> Option<Runs>) -> usize {
    let mut summaries = FxHashMap::<_, Runs>::default();
    let mut pending = Vec::new();
    let mut scopes = Vec::new();
    let trims = may_trim && super::any_leaf(root, |_, _, i| matches!(i, I::Trim));
    // Reduce each fragment as we read it. Only references to unfinished
    // children need a resume point. A flat root needs no stack or cache.
    let mut next = Some((root, 0, Runs::EMPTY));
    'fragments: while let Some((part, start, mut runs)) = next.take().or_else(|| pending.pop()) {
        let elements = part.elements();
        let id = key(elements);
        if start == 0 && summaries.contains_key(&id) {
            continue;
        }
        for (index, &item) in elements.iter().enumerate().skip(start) {
            let current = match item {
                I::Text { source, .. }
                | I::TextIfFlat { source, .. }
                | I::TextIfBreak { source, .. } => {
                    let text = trimmed_text(source.as_str(), trims);
                    let Some(value) = measure(text) else {
                        if !text.is_empty() && matches!(item, I::Text { .. }) {
                            runs.separate();
                        }
                        continue;
                    };
                    if matches!(item, I::Text { .. }) {
                        value
                    } else {
                        value.either(Runs::EMPTY)
                    }
                }
                _ if is_separator(item, trims) => {
                    runs.separate();
                    continue;
                }
                I::StartAlignText(prefix) => {
                    // Trim can expose the end of a pending prefix before the next text.
                    let Some(runs) = measure(trimmed_text(prefix.source, trims)) else {
                        continue;
                    };
                    runs.outside(runs.last)
                }
                I::StartIndentIfBreak { end_offset, .. } | I::StartLineSuffix { end_offset } => {
                    // Keep the closing instruction itself. A nested fragment
                    // can reach the same index while this scope is paused.
                    scopes.push((&elements[index + end_offset as usize], runs));
                    runs = Runs::EMPTY;
                    continue;
                }
                I::EndIndent | I::EndLineSuffix
                    if scopes
                        .last()
                        .is_some_and(|&(end, _)| std::ptr::eq(end, &elements[index])) =>
                {
                    let inner = runs;
                    runs = scopes.pop().unwrap().1;
                    if matches!(item, I::EndLineSuffix) {
                        inner.outside(inner.first)
                    } else {
                        // An unbound group can omit the entire indent scope.
                        inner.either(Runs::EMPTY)
                    }
                }
                _ if super::has_children(item) => {
                    // A named conditional with no binding can omit both arms.
                    let mut alternatives = match item {
                        I::Conditional(c) | I::FlatConditional(c) if c.test.is_named() => {
                            Some(Runs::EMPTY)
                        }
                        _ => None,
                    };
                    children(item, Operation::Clean, |child| {
                        if let Some(&child) = summaries.get(&key(child.elements())) {
                            alternatives =
                                Some(alternatives.map_or(child, |prior| child.either(prior)));
                        } else {
                            // Resume this instruction after every missing child.
                            let resume = next.replace((child, 0, Runs::EMPTY));
                            pending.push(resume.unwrap_or((part, index, runs)));
                        }
                    });
                    if next.is_some() {
                        continue 'fragments;
                    }
                    let Some(value) = alternatives else { continue };
                    value
                }
                _ => continue,
            };
            runs = runs.then(current);
        }
        if pending.is_empty() {
            debug_assert!(scopes.is_empty());
            return runs.bound();
        }
        summaries.insert(id, runs);
    }
    unreachable!("the root always completes last")
}
