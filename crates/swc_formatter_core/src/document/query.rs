//! Width-independent logical queries over a flat DAG.

pub(super) mod runs;

use rustc_hash::FxHashSet;

use super::{
    Condition, Fragment, Group, GroupRequest, Instruction as I, Text,
    transform::{Operation, children, key},
};

pub(super) fn any_text(root: Fragment<'_>, predicate: impl Fn(&str) -> bool) -> bool {
    any_leaf(root, |_, _, element| match *element {
        I::Text { source, .. } | I::TextIfBreak { source, .. } | I::TextIfFlat { source, .. } => {
            predicate(source.as_str())
        }
        I::StartAbsoluteIndentPrefix(prefix) => predicate(prefix.as_str()),
        I::StartAlignText(align) => predicate(align.source),
        _ => false,
    })
}

// A prefix from a source row is only safe to repeat when the guest retains
// the same blank rows. A single optional break within text cannot make an
// empty row. Reject ambiguous layouts rather than choosing a print width.
pub(super) fn matches_blank_lines(
    root: Fragment<'_>,
    mut blanks: impl Iterator<Item = bool>,
) -> bool {
    #[derive(PartialEq, Eq)]
    enum Row {
        Empty,
        Text,
        OptionalBreak,
    }

    let mut pending = vec![root.elements().iter()];
    let mut visited = FxHashSet::default();
    let mut row = Row::Empty;
    while let Some(elements) = pending.last_mut() {
        let Some(&element) = elements.next() else {
            pending.pop();
            continue;
        };
        match element {
            I::Text { source, width } => {
                if !Text::from_parts(source, width).is_single_line() {
                    return false;
                }
                if !source.as_str().trim_matches([' ', '\t']).is_empty() {
                    row = Row::Text;
                }
            }
            I::HardLine
            | I::HardLineOnly
            | I::LiteralLine
            | I::LiteralLineOnly
            | I::LiteralLineAtCurrentIndent => {
                if row == Row::OptionalBreak || blanks.next() != Some(row == Row::Empty) {
                    return false;
                }
                row = Row::Empty;
            }
            I::Fragment { elements, summary } => {
                // Do not expand a shared fragment once per path through a DAG.
                let child = Fragment { elements, summary }.elements();
                if !visited.insert(key(child)) {
                    return false;
                }
                pending.push(child.iter());
            }
            // Conditional text cannot make a row blank once the row contains
            // unconditional text. Named groups store both spellings as fragments.
            I::TextIfBreak { source, width } | I::TextIfFlat { source, width }
                if row == Row::Text && Text::from_parts(source, width).is_single_line() => {}
            I::Conditional(choice) | I::FlatConditional(choice)
                if row == Row::Text
                    && choice.yes.capabilities().is_neutral()
                    && choice.no.capabilities().is_neutral() => {}
            I::TextIfBreak { .. } | I::TextIfFlat { .. } => return false,
            I::StartLineSuffix { .. } | I::LineSuffixBoundary => return false,
            _ if has_children(element) => return false,
            _ if is_line(element) => {
                if row != Row::Text {
                    return false;
                }
                row = Row::OptionalBreak;
            }
            _ => {}
        }
    }
    row != Row::OptionalBreak && blanks.next() == Some(row == Row::Empty) && blanks.next().is_none()
}

fn has_children(element: I<'_>) -> bool {
    matches!(
        element,
        I::Fragment { .. }
            | I::FlatFragment { .. }
            | I::Conditional(_)
            | I::FlatConditional(_)
            | I::CompactGroup(_)
            | I::SourceGroup(_)
    )
}

// Probe the leaves of every retained layout, with their local context.
fn any_leaf(
    root: Fragment<'_>,
    mut predicate: impl FnMut(&[I<'_>], usize, &I<'_>) -> bool,
) -> bool {
    let mut visited = FxHashSet::default();
    // Keep the next slice inline so only branches need a stack.
    let mut pending = Vec::new();
    let mut next = Some(root.elements());
    while let Some(elements) = next.take().or_else(|| pending.pop()) {
        for (index, element) in elements.iter().enumerate() {
            if !has_children(*element) {
                if predicate(elements, index, element) {
                    return true;
                }
                continue;
            }
            children(*element, Operation::Clean, |child| {
                let child = child.elements();
                if visited.insert(key(child))
                    && let Some(previous) = next.replace(child)
                {
                    pending.push(previous);
                }
            });
        }
    }
    false
}

fn is_line(element: I<'_>) -> bool {
    matches!(
        element,
        I::SoftLine
            | I::SoftLineIfGroupBreaks(_)
            | I::IndentedLineGroup(_)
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
        if has_children(element) {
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
                    I::Conditional(c) | I::FlatConditional(c) => {
                        let flat = matches!(element, I::FlatConditional(_));
                        if !matches!(c.test, Condition::MeasuredBreak(_)) {
                            enter(c.yes, flat);
                        }
                        enter(c.no, flat);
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
