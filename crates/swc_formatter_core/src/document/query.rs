//! Width-independent logical queries over a flat DAG.

use rustc_hash::FxHashSet;

use super::{
    FlatLineBounds, Fragment, Group, GroupRequest, Instruction as I, Text, flat_summary,
    transform::{Operation, children, key},
};

pub(super) fn any_text(root: Fragment<'_>, predicate: impl Fn(&str) -> bool) -> bool {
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
            if predicate(text) {
                return true;
            }
        }
    }
    false
}

fn is_line(element: I<'_>) -> bool {
    matches!(
        element,
        I::SoftLine
            | I::SoftLineIfGroupBreaks(_)
            | I::NormalLine
            | I::HardLine
            | I::HardLineOnly
            | I::LiteralLine
            | I::LiteralLineOnly
            | I::LiteralLineAtCurrentIndent
            | I::SoftLiteralLine
            | I::NormalLiteralLine
    )
}

pub(super) fn can_break(root: Fragment<'_>) -> bool {
    any_in_primary_contents(root, is_line)
}

pub(super) fn has_line_breaks(root: Fragment<'_>) -> bool {
    !root.capabilities().is_neutral() && has_line_breaks_in(root.elements())
}

pub(super) fn has_line_breaks_in(elements: &[I<'_>]) -> bool {
    any_in_primary_elements(elements, |element| {
        is_line(element)
            || match element {
                I::Text { source, width }
                | I::TextIfBreak { source, width }
                | I::TextIfFlat { source, width } => {
                    !Text::from_parts(source, width).is_single_line()
                }
                _ => false,
            }
    })
}

pub(super) fn will_break(root: Fragment<'_>) -> bool {
    any_in_primary_contents(root, |element| match element {
        I::BreakParent
        | I::HardLine
        | I::HardLineOnly
        | I::LiteralLine
        | I::LiteralLineOnly
        | I::LiteralLineAtCurrentIndent
        | I::StartGroup {
            request: GroupRequest::Expanded,
            ..
        } => true,
        I::SourceGroup(group) => matches!(group.request(), GroupRequest::Expanded),
        _ => false,
    })
}

/// Recognize a shared flat scope in one linear instruction view. Treat other
/// fragments and decisions as possible line boundaries without traversing them.
pub(super) fn minimum_flat_line_width(
    root: Fragment<'_>,
    child: Fragment<'_>,
    bounds: FlatLineBounds,
) -> Option<usize> {
    let mut column = bounds.prefix;
    let mut indent = Some(bounds.indent);
    let mut seen = false;
    let mut pending_space = false;
    for &element in root.elements() {
        match element {
            I::Fragment { elements, .. } if std::ptr::eq(elements.get(), child.elements()) => {
                if seen {
                    return None;
                }
                column = flat_summary(child.elements())?.advance(column, &mut pending_space);
                seen = true;
            }
            I::Text { source, width }
                if let Some(width) = Text::from_parts(source, width).clean_ascii_width() =>
            {
                column = column
                    .saturating_add(width)
                    .saturating_add(usize::from(pending_space));
                pending_space = false;
            }
            I::StartGroup { .. } | I::StartGroupWithFlatWidth { .. } | I::EndGroup(_) => {}
            I::StartIndent => {
                indent = indent.map(|width| width.saturating_add(bounds.indent_width));
            }
            I::EndIndent => {
                indent = indent.map(|width| width.saturating_sub(bounds.indent_width));
            }
            I::TextIfBreak { source, width } | I::TextIfFlat { source, width }
                if Text::from_parts(source, width).is_single_line() => {}
            _ if seen => return Some(column),
            _ => {
                column = match element {
                    I::SoftLine | I::NormalLine | I::SoftLineIfGroupBreaks(_) => {
                        column.min(indent.unwrap_or_default())
                    }
                    I::StartAbsoluteIndent { .. }
                    | I::StartIndentIfBreak { .. }
                    | I::StartDedent
                    | I::StartDedentToRoot
                    | I::EndRichIndent(_) => {
                        indent = None;
                        0
                    }
                    _ => 0,
                };
                pending_space = false;
            }
        }
    }
    seen.then(|| column.saturating_add(bounds.suffix))
}

enum Scan<'a> {
    Found,
    Descend {
        remaining: &'a [I<'a>],
        element: I<'a>,
    },
    End,
}

// Keep graph bookkeeping out of the flat scan's register allocation.
#[inline(never)]
fn scan<'a, const FLAT: bool>(
    elements: &'a [I<'a>],
    predicate: &impl Fn(I<'a>) -> bool,
) -> Scan<'a> {
    let mut elements = elements.iter();
    while let Some(&source) = elements.next() {
        let element = if FLAT {
            let Some(element) = source.flattened() else {
                continue;
            };
            element
        } else {
            source
        };
        if predicate(element) {
            return Scan::Found;
        }
        if matches!(
            element,
            I::Fragment { .. }
                | I::FlatFragment { .. }
                | I::IfBreak(_)
                | I::FlatIfBreak(_)
                | I::CompactGroup(_)
                | I::SourceGroup(_)
        ) {
            return Scan::Descend {
                remaining: elements.as_slice(),
                element,
            };
        }
    }
    Scan::End
}

fn any_in_primary_contents<'a>(root: Fragment<'a>, predicate: impl Fn(I<'a>) -> bool) -> bool {
    if root.capabilities().is_neutral() {
        return false;
    }
    any_in_primary_elements(root.elements(), predicate)
}

fn any_in_primary_elements<'a>(elements: &'a [I<'a>], predicate: impl Fn(I<'a>) -> bool) -> bool {
    let mut pending = Vec::new();
    let mut visited = FxHashSet::default();
    let mut current = (elements, false);
    loop {
        let (elements, flat) = current;
        let scanned = if flat {
            scan::<true>(elements, &predicate)
        } else {
            scan::<false>(elements, &predicate)
        };
        let resume = match scanned {
            Scan::Found => return true,
            Scan::End => None,
            Scan::Descend { remaining, element } => {
                let mut child = None;
                let mut enter = |fragment: Fragment<'a>, child_flat| {
                    if fragment.capabilities().is_neutral() {
                        return;
                    }
                    let next = fragment.elements();
                    if !visited.insert((next.as_ptr() as usize, next.len(), child_flat)) {
                        return;
                    }
                    if let Some(previous) = child.replace((next, child_flat)) {
                        pending.push(previous);
                    } else if !remaining.is_empty() {
                        pending.push((remaining, flat));
                    }
                };
                match element {
                    I::Fragment { elements, summary } => {
                        enter(Fragment { elements, summary }, false)
                    }
                    I::FlatFragment { elements, summary } => {
                        enter(Fragment { elements, summary }, true)
                    }
                    I::IfBreak(c) | I::FlatIfBreak(c) => {
                        let flat = matches!(element, I::FlatIfBreak(_));
                        enter(c.broken, flat);
                        enter(c.flat, flat);
                    }
                    I::CompactGroup(group) => enter(group.primary(), false),
                    I::SourceGroup(group) => enter(group.primary(), false),
                    _ => unreachable!("the scan only yields child-bearing instructions"),
                }
                child.or_else(|| (!remaining.is_empty()).then_some((remaining, flat)))
            }
        };
        let Some(next) = resume.or_else(|| pending.pop()) else {
            return false;
        };
        current = next;
    }
}
