//! Logical operations over immutable instruction fragments.

use rustc_hash::FxHashMap;
use swc_next_allocator::{Allocator, vec::ArenaVec};

use super::{
    Condition, ConditionTarget, Conditional, Doc, FlatFragment, Fragment, FragmentSummary, Group,
    GroupId, GroupRequest, Instruction, Text,
    facts::{Facts, GroupBoundary, ScopeFacts},
    flat_summary,
};

pub(super) type FragmentKey = (usize, usize);

pub(super) fn key(elements: &[Instruction<'_>]) -> FragmentKey {
    (elements.as_ptr() as usize, elements.len())
}

pub(super) fn remove_lines<'a>(allocator: &'a Allocator, root: Fragment<'a>) -> Fragment<'a> {
    rewrite(allocator, root, Operation::RemoveLines)
}

pub(super) fn inline<'a>(allocator: &'a Allocator, root: Fragment<'a>) -> Fragment<'a> {
    rewrite(allocator, root, Operation::Inline)
}

pub(super) fn replace_end_of_line<'a>(doc: Doc<'a>, replacement: Option<Doc<'a>>) -> Doc<'a> {
    // Only LF inside text needs replacing. Explicit line instructions are already structural.
    if !doc.root.summary.has_multiline_text() {
        return doc;
    }
    let allocator = doc.allocator;
    let mut group_count = doc.group_count;
    let replacement_label_data = replacement
        .as_ref()
        .filter(|doc| doc.root.summary.has_labels())
        .map(|doc| doc.label_data);
    let replacement = match replacement {
        Some(replacement) => import_doc(allocator, &replacement, &mut group_count),
        None => summarize_array(allocator, [Instruction::LiteralLine]),
    };
    let original = doc.root;
    let updated = rewrite(
        allocator,
        original,
        Operation::ReplaceEndOfLine(replacement),
    );
    let mut doc = Doc {
        root: updated,
        ..doc
    };
    if key(updated.elements()) != key(original.elements()) {
        doc.group_count = group_count;
        if let Some(data) = replacement_label_data {
            doc.label_data = if !original.summary.has_labels() || doc.label_data == data {
                data
            } else {
                &[]
            };
        }
    }
    doc
}

pub(super) fn import_doc<'a>(
    allocator: &'a Allocator,
    doc: &Doc<'a>,
    group_count: &mut u32,
) -> Fragment<'a> {
    let next_count = group_count
        .checked_add(doc.group_count)
        .expect("document group count exceeds u32 capacity");
    let imported = if *group_count == 0 || doc.group_count == 0 {
        doc.root
    } else {
        rewrite(allocator, doc.root, Operation::Remap(*group_count))
    };
    *group_count = next_count;
    imported
}

#[derive(Clone, Copy)]
pub(super) enum Operation<'a, 'op> {
    RemoveLines,
    PreserveBlankIndent,
    TrimBlankIndent,
    Inline,
    Unwrap { anonymous: bool },
    ReplaceEndOfLine(Fragment<'a>),
    Remap(u32),
    Labels(&'op [Option<Fragment<'a>>]),
    Text(&'op dyn Fn(&'a str) -> Option<Fragment<'a>>),
    Clean,
}

impl Operation<'_, '_> {
    fn removes_lines(self) -> bool {
        matches!(self, Self::RemoveLines | Self::Inline)
    }

    fn preserves_scope(self, flags: u16) -> bool {
        match self {
            Self::Remap(_) => flags & FragmentSummary::HAS_GROUP_IDS == 0,
            Self::Labels(_) => flags & FragmentSummary::HAS_LABELS == 0,
            // Only hard and literal lines can affect blank indentation. A
            // non-primary candidate may contain either without propagating it.
            Self::PreserveBlankIndent | Self::TrimBlankIndent => {
                flags & (FragmentSummary::INTRINSIC_LINES | FragmentSummary::HAS_ALTERNATIVES) == 0
            }
            _ => false,
        }
    }

    // Substitutions and group renaming preserve ordinary layout markers.
    // Openers with an end offset must still track their rewritten closing marker.
    fn can_copy(self, element: &Instruction<'_>) -> bool {
        use Instruction as I;

        let preserves_text = match self {
            Self::Labels(_) | Self::Remap(_) => true,
            Self::Text(_) => false,
            _ => return false,
        };
        match element {
            I::Text { .. } | I::TextIfFlat { .. } | I::TextIfBreak { .. } => preserves_text,
            I::NormalLine
            | I::SoftLine
            | I::HardLine
            | I::LiteralLine
            | I::EndGroup(_)
            | I::StartIndent
            | I::EndIndent
            | I::StartFill
            | I::EndFill
            | I::EndFillPart => true,
            _ => false,
        }
    }
}

#[inline(always)]
pub(super) fn children<'a>(
    element: Instruction<'a>,
    operation: Operation<'a, '_>,
    mut push: impl FnMut(Fragment<'a>),
) {
    match element {
        Instruction::Fragment { elements, summary }
        | Instruction::FlatFragment { elements, summary } => push(Fragment { elements, summary }),
        Instruction::Conditional(c) | Instruction::FlatConditional(c) => {
            push(c.no);
            if !operation.removes_lines() || !matches!(c.test, Condition::Break(_)) {
                push(c.yes);
            }
        }
        Instruction::CompactGroup(group) if matches!(operation, Operation::Inline) => {
            push(group.primary())
        }
        Instruction::SourceGroup(group) if matches!(operation, Operation::Inline) => {
            push(group.primary())
        }
        Instruction::CompactGroup(group) => group.source_fragments().for_each(push),
        Instruction::SourceGroup(group) => group.source_fragments().for_each(push),
        _ => {}
    }
}

enum Work<'a> {
    Enter {
        elements: &'a [Instruction<'a>],
        summary: Option<FragmentSummary>,
    },
    Rewrite {
        elements: &'a [Instruction<'a>],
        summary: Option<FragmentSummary>,
        capacity: u32,
    },
}

pub(super) fn rewrite<'a>(
    allocator: &'a Allocator,
    root: Fragment<'a>,
    operation: Operation<'a, '_>,
) -> Fragment<'a> {
    // Leave preserved scopes out of both the work list and the result map.
    // Their original fragments are available directly to the parent.
    if root.elements().is_empty() || operation.preserves_scope(root.summary.0) {
        return root;
    }
    let mut mapped = FxHashMap::default();
    let mut nodes = FxHashMap::default();
    let mut texts = FxHashMap::default();
    // Scopes finish in postorder. Only the sealed instructions survive a rewrite.
    let mut updated = Vec::new();
    let mut ends = Vec::new();
    let mut groups = Vec::new();
    let mut pending = vec![Work::Enter {
        elements: root.elements(),
        summary: Some(root.summary),
    }];
    while let Some(work) = pending.pop() {
        let (elements, original_summary, capacity) = match work {
            Work::Enter { elements, summary } => (elements, summary, None),
            Work::Rewrite {
                elements,
                summary,
                capacity,
            } => (elements, summary, Some(capacity)),
        };
        let id = key(elements);
        if mapped.contains_key(&id) {
            continue;
        }
        let operation = if let Operation::Unwrap { anonymous } = operation {
            // A flat view drops indentation. A suffix queued outside this
            // fragment can force a newline at a boundary inside it.
            if anonymous
                && let Some(summary) = original_summary
                && summary.0
                    & (FragmentSummary::REQUIRED
                        | FragmentSummary::HAS_LABELS
                        | FragmentSummary::HAS_ALTERNATIVES
                        | FragmentSummary::HAS_SUFFIX_BOUNDARY)
                    == 0
                && let Some(flat) = Fragment::new(elements, summary).try_flat()
            {
                mapped.insert(
                    id,
                    summarize_array(allocator, [Instruction::flat_fragment(flat)]),
                );
                continue;
            }
            // Forced groups own their breaks. Their children still get to
            // choose between preserving a break and projecting optional lines.
            let forced = matches!(elements.first(), Some(Instruction::StartGroup { effect, .. }) if effect.preferred_breaks());
            if forced {
                Operation::Clean
            } else {
                Operation::Inline
            }
        } else {
            operation
        };
        let Some(capacity) = capacity else {
            let ready = pending.len();
            // Root fragments have checked u32 lengths, and every scheduled
            // slice is either another fragment or a subslice of one.
            debug_assert!(u32::try_from(elements.len()).is_ok());
            let capacity = elements.len() as u32;
            pending.push(Work::Rewrite {
                elements,
                summary: original_summary,
                capacity,
            });
            for (_, scope) in scopes(elements, operation) {
                match scope {
                    Scope::Copy(_) => {}
                    Scope::Element(element) => {
                        children(*element, operation, |child| {
                            if !operation.preserves_scope(child.summary.0) {
                                pending.push(Work::Enter {
                                    elements: child.elements(),
                                    summary: Some(child.summary),
                                });
                            }
                        });
                    }
                    Scope::Group(scope) => {
                        // This inline body becomes one shared reference. Carry its
                        // emitted size instead of reserving the whole nested slice.
                        let Work::Rewrite { capacity, .. } = &mut pending[ready] else {
                            unreachable!(
                                "the parent rewrite remains scheduled while entering children"
                            )
                        };
                        *capacity -= (scope.len() - 1) as u32;
                        if !operation.preserves_scope(group_facts(scope).flags()) {
                            pending.push(Work::Enter {
                                elements: scope,
                                summary: None,
                            });
                        }
                    }
                }
            }
            continue;
        };
        let lookup = |fragment: Fragment<'a>| {
            if operation.preserves_scope(fragment.summary.0) {
                fragment
            } else {
                mapped[&key(fragment.elements())]
            }
        };
        let mut changed = false;
        updated.clear();
        updated.reserve(capacity as usize);
        ends.clear();
        let mut skipped_label_depth = 0usize;
        for (source_index, scope) in scopes(elements, operation) {
            if let Some(&(end, start)) = ends.last()
                && end == source_index
            {
                let distance = u32::try_from(updated.len() - start)
                    .expect("document instruction distance exceeds u32 capacity");
                *end_offset(&mut updated[start]).unwrap() = distance;
                ends.pop();
            }
            if let Operation::Labels(labels) = operation {
                match scope {
                    Scope::Element(Instruction::StartLabel(id)) => {
                        if skipped_label_depth != 0 {
                            skipped_label_depth += 1;
                        } else if let Some(Some(replacement)) = labels.get(id.0 as usize) {
                            updated.push(Instruction::fragment(*replacement));
                            skipped_label_depth = 1;
                        }
                        changed = true;
                        continue;
                    }
                    Scope::Element(Instruction::EndLabel) => {
                        skipped_label_depth = skipped_label_depth.saturating_sub(1);
                        changed = true;
                        continue;
                    }
                    _ if skipped_label_depth != 0 => continue,
                    _ => {}
                }
            }
            match scope {
                Scope::Copy([item]) => updated.push(*item),
                Scope::Copy(run) => updated.extend_from_slice(run),
                Scope::Element(element) => {
                    if matches!(operation, Operation::TrimBlankIndent)
                        && literal_line(element)
                        && updated.last().is_some_and(literal_line)
                    {
                        updated.push(Instruction::Trim);
                        changed = true;
                    }
                    if matches!(operation, Operation::PreserveBlankIndent)
                        && matches!(element, Instruction::HardLine | Instruction::Trim)
                        && restore_blank_root(&mut updated)
                    {
                        changed = true;
                        if matches!(element, Instruction::Trim) {
                            continue;
                        }
                    }
                    if operation.removes_lines()
                        && matches!(
                            element,
                            Instruction::SoftLine
                                | Instruction::SoftLiteralLine
                                | Instruction::SoftLineIfGroupBreaks(_)
                                | Instruction::TextIfBreak { .. }
                        )
                    {
                        // A removed break has no text and needs no printer state.
                        changed = true;
                        continue;
                    }
                    // These nodes carry identity across distinct fragment views.
                    let node = element.group_key();
                    let mut map =
                        || map_element(allocator, *element, operation, lookup, &mut texts);
                    let next = match node {
                        Some(node) => *nodes.entry(node).or_insert_with(map),
                        None => map(),
                    };
                    changed |= next.is_some();
                    let mut next = next.unwrap_or(*element);
                    if let Some(distance) = end_offset(&mut next) {
                        ends.push((source_index + *distance as usize, updated.len()));
                    }
                    updated.push(next);
                }
                Scope::Group(scope) => {
                    let facts = group_facts(scope);
                    let fragment = if operation.preserves_scope(facts.flags()) {
                        Fragment::new(scope, facts.finish(scope))
                    } else {
                        mapped[&key(scope)]
                    };
                    changed |= key(scope) != key(fragment.elements());
                    updated.push(Instruction::fragment(fragment));
                }
            }
        }
        // Renaming IDs preserves layout facts and cached measurements. An
        // inline group only needs its capabilities classified when sealed.
        let summary = if matches!(operation, Operation::Remap(_)) {
            original_summary.unwrap_or_else(|| group_facts(elements).finish(&updated))
        } else if let Some(summary) = original_summary
            && !changed
        {
            summary
        } else {
            summarize_elements(&mut updated, &mut groups)
        };
        let result = if changed {
            Fragment::seal(allocator, &updated, summary)
        } else {
            Fragment::new(elements, summary)
        };
        mapped.insert(id, result);
    }
    mapped[&key(root.elements())]
}

fn literal_line(element: &Instruction<'_>) -> bool {
    use Instruction as I;
    matches!(
        element,
        I::LiteralLine | I::LiteralLineOnly | I::LiteralLineAtCurrentIndent
    )
}

// A blank row belongs to the host. Discard the guest's pending indentation
// but keep the marked root, including any spaces after the last quote marker.
fn restore_blank_root(elements: &mut [Instruction<'_>]) -> bool {
    use Instruction as I;
    for item in elements.iter_mut().rev() {
        match item {
            I::LiteralLineAtCurrentIndent | I::LiteralLine => {
                *item = I::LiteralLine;
                return true;
            }
            I::EndAlign { .. } | I::EndIndent | I::EndRichIndent(_) | I::BreakParent => {}
            _ => return false,
        }
    }
    false
}

fn end_offset<'e>(element: &'e mut Instruction<'_>) -> Option<&'e mut u32> {
    match element {
        Instruction::StartGroup { end_offset, .. }
        | Instruction::StartGroupWithFlatWidth { end_offset, .. }
        | Instruction::StartFillPart { end_offset }
        | Instruction::StartLineSuffix { end_offset }
        | Instruction::StartIndentIfBreak { end_offset, .. } => Some(end_offset),
        _ => None,
    }
}

enum Scope<'a> {
    Element(&'a Instruction<'a>),
    Copy(&'a [Instruction<'a>]),
    Group(&'a [Instruction<'a>]),
}

// Canonicalize complete inline groups so overlapping fragment views share the
// same rewritten group. The enclosing group itself stays inline in its scope.
fn scopes<'a>(
    elements: &'a [Instruction<'a>],
    operation: Operation<'a, '_>,
) -> impl Iterator<Item = (usize, Scope<'a>)> {
    let mut index = 0;
    std::iter::from_fn(move || {
        use Instruction as I;
        let start = index;
        let element = elements.get(start)?;
        index += 1;
        if let I::StartGroup { end_offset, .. } | I::StartGroupWithFlatWidth { end_offset, .. } =
            element
        {
            let end = start + *end_offset as usize + 1;
            if start != 0 || end != elements.len() {
                index = end;
                return Some((start, Scope::Group(&elements[start..index])));
            }
        }
        // Both passes skip runs that need neither child traversal nor a rewrite.
        // A closing marker must start a step so its opener's offset can be patched.
        if operation.can_copy(element) {
            while let Some(next) = elements.get(index) {
                if !operation.can_copy(next)
                    || matches!(
                        next,
                        I::EndIndent | I::EndGroup(_) | I::EndFillPart | I::EndLineSuffix
                    )
                {
                    break;
                }
                index += 1;
            }
            return Some((start, Scope::Copy(&elements[start..index])));
        }
        Some((start, Scope::Element(element)))
    })
}

// Inline groups carry the same facts as fragments, stored on the closing marker.
fn group_facts(group: &[Instruction<'_>]) -> ScopeFacts {
    let Some(Instruction::EndGroup(facts)) = group.last() else {
        unreachable!("inline group ends with its closing marker")
    };
    *facts
}

fn same(left: Fragment<'_>, right: Fragment<'_>) -> bool {
    key(left.elements()) == key(right.elements())
}

pub(super) fn map_element<'a>(
    allocator: &'a Allocator,
    element: Instruction<'a>,
    operation: Operation<'a, '_>,
    lookup: impl Fn(Fragment<'a>) -> Fragment<'a>,
    texts: &mut FxHashMap<&'a str, Fragment<'a>>,
) -> Option<Instruction<'a>> {
    use Instruction as I;

    if matches!(operation, Operation::PreserveBlankIndent) && matches!(element, I::HardLine) {
        return Some(I::LiteralLineAtCurrentIndent);
    }

    if operation.removes_lines() {
        match element {
            I::NormalLine | I::NormalLiteralLine => return Some(I::text(Text::new(" "))),
            I::IndentedLineGroup(id) => {
                // Removing the line must retain the group's binding for later conditions.
                return Some(I::fragment(summarize_array(
                    allocator,
                    [
                        I::StartGroup {
                            request: GroupRequest::Auto,
                            effect: Default::default(),
                            id: Some(id),
                            end_offset: 4,
                        },
                        I::StartIndent,
                        I::text(Text::new(" ")),
                        I::EndIndent,
                        I::EndGroup(ScopeFacts::default()),
                    ],
                )));
            }
            I::TextIfFlat { source, width } => return Some(I::Text { source, width }),
            I::Conditional(c) if matches!(c.test, Condition::Break(_)) => {
                return Some(I::fragment(lookup(c.no)));
            }
            I::FlatConditional(c) if matches!(c.test, Condition::Break(_)) => {
                return Some(I::flat_fragment(FlatFragment(lookup(c.no))));
            }
            _ => {}
        }
    }

    if matches!(operation, Operation::Inline) {
        match element {
            I::CompactGroup(group) => return Some(I::fragment(lookup(group.primary()))),
            I::SourceGroup(group) => {
                let contents = lookup(group.primary());
                let Some(id) = group.id() else {
                    return Some(I::fragment(contents));
                };
                let group = summarize_array(
                    allocator,
                    [
                        I::StartGroup {
                            request: group.request(),
                            effect: Default::default(),
                            id: Some(id),
                            end_offset: 2,
                        },
                        I::fragment(contents),
                        I::EndGroup(ScopeFacts::default()),
                    ],
                );
                return Some(I::fragment(group));
            }
            _ => {}
        }
    }

    let remap_id = |id: GroupId| match operation {
        Operation::Remap(offset) if offset != 0 => Some(GroupId(
            id.0.checked_add(offset)
                .expect("document group ID exceeds u32 capacity"),
        )),
        _ => None,
    };
    let remap_target = |target| match target {
        ConditionTarget::Current => None,
        ConditionTarget::Group(id) => remap_id(id).map(ConditionTarget::Group),
    };

    match element {
        I::Text { source, .. } | I::TextIfFlat { source, .. } | I::TextIfBreak { source, .. } => {
            let source = source.as_str();
            let fragment = match operation {
                Operation::Text(map) => {
                    if let Some(&cached) = texts.get(source) {
                        cached
                    } else {
                        let fragment = map(source)?;
                        texts.insert(source, fragment);
                        fragment
                    }
                }
                Operation::ReplaceEndOfLine(replacement) if source.contains('\n') => {
                    *texts.entry(source).or_insert_with(|| {
                        let mut lines = source.split('\n');
                        let mut elements = vec![I::text(Text::new(lines.next().unwrap()))];
                        for line in lines {
                            elements.push(I::fragment(replacement));
                            elements.push(I::text(Text::new(line)));
                        }
                        summarize(allocator, elements)
                    })
                }
                _ => return None,
            };
            if matches!(element, I::Text { .. }) {
                return Some(I::fragment(fragment));
            }
            let empty = summarize(allocator, Vec::new());
            let (broken, flat) = if matches!(element, I::TextIfBreak { .. }) {
                (fragment, empty)
            } else {
                (empty, fragment)
            };
            Some(I::Conditional(allocator.alloc(Conditional {
                test: Condition::Break(ConditionTarget::Current),
                yes: broken,
                no: flat,
            })))
        }
        I::Fragment { elements, summary } | I::FlatFragment { elements, summary } => {
            let original = Fragment { elements, summary };
            let updated = lookup(original);
            if same(original, updated) {
                None
            } else if matches!(element, I::FlatFragment { .. }) {
                Some(I::flat_fragment(FlatFragment(updated)))
            } else {
                Some(I::fragment(updated))
            }
        }
        I::Conditional(c) | I::FlatConditional(c) => {
            let yes = lookup(c.yes);
            let no = lookup(c.no);
            if matches!(operation, Operation::Clean)
                && yes.elements().is_empty()
                && no.elements().is_empty()
            {
                return Some(I::text(Text::new("")));
            }
            let test = match c.test {
                Condition::Break(target) => remap_target(target).map(Condition::Break),
                Condition::MeasuredBreak(ids) => match operation {
                    Operation::Remap(offset) if offset != 0 => {
                        let mut mapped = ArenaVec::with_capacity_in(ids.get().len(), allocator);
                        for &id in ids.get() {
                            mapped.push(remap_id(id).unwrap());
                        }
                        Some(Condition::MeasuredBreak(super::thin::ThinSlice::new(
                            mapped.into_bump_slice(),
                        )))
                    }
                    _ => None,
                },
                Condition::IndentWidth(_) => None,
            };
            if test.is_none() && same(c.yes, yes) && same(c.no, no) {
                return None;
            }
            let updated = allocator.alloc(Conditional {
                test: test.unwrap_or(c.test),
                yes,
                no,
            });
            Some(if matches!(element, I::FlatConditional(_)) {
                I::FlatConditional(updated)
            } else {
                I::Conditional(updated)
            })
        }
        I::CompactGroup(group) => group.map_sources(allocator, lookup, remap_id),
        I::SourceGroup(group) => group.map_sources(allocator, lookup, remap_id),
        I::StartGroup {
            request,
            effect,
            id: Some(id),
            end_offset,
        } => remap_id(id).map(|id| I::StartGroup {
            request,
            effect,
            id: Some(id),
            end_offset,
        }),
        I::IndentedLineGroup(id) => remap_id(id).map(I::IndentedLineGroup),
        I::SoftLineIfGroupBreaks(id) => remap_id(id).map(I::SoftLineIfGroupBreaks),
        I::StartIndentIfBreak {
            target,
            negate,
            end_offset,
        } => remap_target(target).map(|target| I::StartIndentIfBreak {
            target,
            negate,
            end_offset,
        }),
        _ => None,
    }
}

// Recompute cached facts once for a rewritten scope.
pub(super) fn summarize<'a>(
    allocator: &'a Allocator,
    mut elements: Vec<Instruction<'a>>,
) -> Fragment<'a> {
    let summary = summarize_elements(&mut elements, &mut Vec::new());
    Fragment::seal(allocator, &elements, summary)
}

/// Construct fixed instruction sequences directly in the arena.
pub(super) fn summarize_array<'a, const N: usize>(
    allocator: &'a Allocator,
    mut elements: [Instruction<'a>; N],
) -> Fragment<'a> {
    let summary = summarize_elements(&mut elements, &mut Vec::new());
    Fragment::new(allocator.alloc(elements), summary)
}

fn summarize_elements(
    elements: &mut [Instruction<'_>],
    groups: &mut Vec<(usize, ScopeFacts)>,
) -> FragmentSummary {
    use Instruction as I;

    let mut facts = Facts::default();
    groups.clear();
    for index in 0..elements.len() {
        match facts.observe(elements[index]) {
            GroupBoundary::Start => {
                groups.push((index, facts.begin_group()));
            }
            GroupBoundary::End => {
                let (start, outer) = groups.pop().expect("group scopes are balanced");
                let inner = match &mut elements[start] {
                    I::StartGroup {
                        request,
                        effect,
                        id,
                        ..
                    } => {
                        let inner = facts.end_group(*request, *id, outer);
                        *effect = inner.effect();
                        inner
                    }
                    I::StartGroupWithFlatWidth { end_offset, .. } => {
                        let inner = facts.end_group(GroupRequest::Auto, None, outer);
                        let end_offset = *end_offset;
                        elements[start] = match flat_summary(&elements[start + 1..index]) {
                            Some(summary) => I::StartGroupWithFlatWidth {
                                summary,
                                end_offset,
                            },
                            None => I::StartGroup {
                                request: GroupRequest::Auto,
                                effect: inner.effect(),
                                id: None,
                                end_offset,
                            },
                        };
                        inner
                    }
                    _ => unreachable!(),
                };
                elements[index] = I::EndGroup(inner);
            }
            GroupBoundary::None => {}
        }
    }
    facts.scope.finish(elements)
}
