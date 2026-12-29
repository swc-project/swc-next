//! Layout-preserving operations on replaceable document scopes.

use rustc_hash::FxHashMap;
use swc_next_allocator::Allocator;

use super::{
    Conditional, FlatFragment, Fragment, Group, Instruction as I,
    transform::{Operation, children, key, summarize, summarize_array},
};

type Range = Option<(usize, usize)>;

/// Freeze the surrounding flat layout before a label can receive an independent
/// guest. An ordinary lazy flat view would also flatten the eventual replacement.
pub(super) fn project<'a>(arena: &'a Allocator, root: FlatFragment<'a>) -> Fragment<'a> {
    let mut mapped = FxHashMap::default();
    let mut pending = vec![(root.0, false)];
    while let Some((fragment, ready)) = pending.pop() {
        let elements = fragment.elements();
        let id = key(elements);
        if mapped.contains_key(&id) {
            continue;
        }
        if !fragment.summary.has_labels() {
            mapped.insert(
                id,
                summarize_array(arena, [I::flat_fragment(FlatFragment(fragment))]),
            );
            continue;
        }
        if !ready {
            pending.push((fragment, true));
            for element in elements.iter().filter_map(|e| e.flattened()) {
                children(element, Operation::Clean, |child| {
                    pending.push((child, false))
                });
            }
            continue;
        }
        let lookup = |fragment: Fragment<'_>| mapped[&key(fragment.elements())];
        let mut output = Vec::with_capacity(elements.len());
        let mut indents = Vec::new();
        for (index, &element) in elements.iter().enumerate() {
            if let Some(&(end, start)) = indents.last()
                && end == index
            {
                let distance = u32::try_from(output.len() - start)
                    .expect("document indent exceeds u32 capacity");
                let I::StartIndentIfBreak { end_offset, .. } = &mut output[start] else {
                    unreachable!()
                };
                *end_offset = distance;
                output.push(I::EndIndent);
                indents.pop();
                continue;
            }
            let Some(projected) = element.flattened() else {
                continue;
            };
            output.push(match projected {
                I::FlatFragment { elements, summary } => {
                    I::fragment(lookup(Fragment { elements, summary }))
                }
                I::FlatConditional(c) => I::Conditional(arena.alloc(Conditional {
                    test: c.test,
                    yes: lookup(c.yes),
                    no: lookup(c.no),
                })),
                I::StartIndentIfBreak { end_offset, .. } => {
                    indents.push((index + end_offset as usize, output.len()));
                    projected
                }
                _ => projected,
            });
        }
        mapped.insert(id, summarize(arena, output));
    }
    mapped[&key(root.0.elements())]
}

pub(super) fn in_order(root: Fragment<'_>, count: usize) -> bool {
    if !root.summary.has_labels() {
        return count == 0;
    }

    // Most guests have one layout and empty slots. No visited map is needed
    // because revisiting a labeled fragment would repeat its first slot.
    // Restart with the graph traversal for alternatives, fallbacks or suffixes.
    let mut pending = Vec::new();
    let mut elements = root.elements();
    let mut next = 0;
    loop {
        while let Some((&element, rest)) = elements.split_first() {
            elements = match element {
                I::StartLabel(label) => {
                    let [I::EndLabel, tail @ ..] = rest else {
                        return layouts_in_order(root, count);
                    };
                    if next >= count || label.0 as usize != next {
                        return false;
                    }
                    next += 1;
                    tail
                }
                I::Fragment { elements, summary } | I::FlatFragment { elements, summary }
                    if summary.has_labels() =>
                {
                    if !rest.is_empty() {
                        pending.push(rest);
                    }
                    elements.get()
                }
                I::StartLineSuffix { .. }
                | I::Conditional(_)
                | I::FlatConditional(_)
                | I::CompactGroup(_)
                | I::SourceGroup(_) => return layouts_in_order(root, count),
                _ => rest,
            };
        }
        let Some(rest) = pending.pop() else {
            return next == count;
        };
        elements = rest;
    }
}

fn layouts_in_order(root: Fragment<'_>, count: usize) -> bool {
    let mut ranges = FxHashMap::default();
    let mut pending = vec![(root, false)];
    while let Some((fragment, ready)) = pending.pop() {
        let id = key(fragment.elements());
        if ranges.contains_key(&id) {
            continue;
        }
        if !fragment.summary.has_labels() {
            ranges.insert(id, None);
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
        let lookup = |fragment: Fragment<'_>| ranges[&key(fragment.elements())];
        let mut range: Range = None;
        let mut suffix = 0usize;
        let mut in_label = false;
        for &element in fragment.elements() {
            let part = match element {
                I::StartLabel(id) => {
                    if in_label || id.0 as usize >= count {
                        return false;
                    }
                    in_label = true;
                    Some((id.0 as usize, id.0 as usize + 1))
                }
                I::EndLabel => {
                    in_label = false;
                    continue;
                }
                I::StartLineSuffix { .. } => {
                    suffix += 1;
                    continue;
                }
                I::EndLineSuffix => {
                    suffix -= 1;
                    continue;
                }
                I::Fragment { elements, summary } | I::FlatFragment { elements, summary } => {
                    lookup(Fragment { elements, summary })
                }
                I::Conditional(c) | I::FlatConditional(c) => {
                    let value = lookup(c.no);
                    if value != lookup(c.yes) {
                        return false;
                    }
                    value
                }
                I::CompactGroup(group) => {
                    let value = lookup(group.primary());
                    if group.source_fragments().any(|child| lookup(child) != value) {
                        return false;
                    }
                    value
                }
                I::SourceGroup(group) => {
                    let value = lookup(group.primary());
                    if group.source_fragments().any(|child| lookup(child) != value) {
                        return false;
                    }
                    value
                }
                _ => continue,
            };
            if let Some((start, end)) = part {
                if suffix != 0 || in_label && !matches!(element, I::StartLabel(_)) {
                    return false;
                }
                if range.is_some_and(|(_, previous)| previous != start) {
                    return false;
                }
                range = Some((range.map_or(start, |(first, _)| first), end));
            }
        }
        ranges.insert(id, range);
    }
    ranges[&key(root.elements())] == (count != 0).then_some((0, count))
}
