//! Compact, versioned document transport. No Rust pointers cross the bridge.
//!
//! Header: `SWCD`, version u32, fragment count u32, string-pool length u32.
//! Then (byte length u32, instructions) per fragment, followed by UTF-8 strings.
//! An optional label table follows the string pool. Its byte length excludes
//! the length word itself, followed by a nonzero count and length-prefixed
//! opaque records in label ID order. Integers are little endian.
use rustc_hash::FxHashMap;

use super::{
    Condition, ConditionTarget, Doc, DocumentBufferError, Fragment, Group, GroupId, IndentRange,
    Instruction, instruction::IndentPart,
};

pub(crate) fn encode(document: Doc<'_>) -> Vec<u8> {
    let (mut output, _) = encode_layout(&document, &[]);
    output.extend_from_slice(document.label_data);
    output
}

pub(super) fn encode_with_label_data<'a>(
    document: Doc<'a>,
    records: &[impl AsRef<[u8]>],
    exports: &[Fragment<'a>],
) -> Result<Vec<u8>, DocumentBufferError> {
    let count = u32::try_from(records.len()).map_err(|_| DocumentBufferError::LimitExceeded)?;
    let (mut output, max_label) = encode_layout(&document, exports);
    if count == 0 {
        return Ok(output);
    }
    if max_label.is_some_and(|id| id >= count) {
        return Err(DocumentBufferError::InvalidDocument);
    }
    let start = output.len();
    reserve_label_data(&mut output, 8)?;
    output.extend(0u32.to_le_bytes());
    output.extend(count.to_le_bytes());
    for record in records {
        let bytes = record.as_ref();
        let size = bytes
            .len()
            .checked_add(4)
            .ok_or(DocumentBufferError::LimitExceeded)?;
        reserve_label_data(&mut output, size)?;
        word(&mut output, bytes.len());
        output.extend_from_slice(bytes);
    }
    let length = (output.len() - start - 4) as u32;
    output[start..start + 4].copy_from_slice(&length.to_le_bytes());
    Ok(output)
}

fn reserve_label_data(output: &mut Vec<u8>, size: usize) -> Result<(), DocumentBufferError> {
    if output
        .len()
        .checked_add(size)
        .is_none_or(|len| len > u32::MAX as usize)
    {
        return Err(DocumentBufferError::LimitExceeded);
    }
    output
        .try_reserve(size)
        .map_err(|_| DocumentBufferError::LimitExceeded)
}

fn encode_layout<'a>(document: &Doc<'a>, exports: &[Fragment<'a>]) -> (Vec<u8>, Option<u32>) {
    let mut encoder = Encoder {
        normalize_groups: document.root.has_source_groups()
            || exports.iter().any(|f| f.has_source_groups()),
        ..Encoder::default()
    };
    encoder.reference(document.root.elements(), false);
    // Reserve stable wire IDs for the caller's roots before discovering their shared children.
    for fragment in exports {
        let elements = fragment.elements();
        let id = encoder.pending.len();
        encoder
            .fragment_ids
            .entry((elements.as_ptr() as usize, elements.len(), false, false))
            .or_insert(id);
        encoder.pending.push((elements, false, false));
    }
    // Fragments form a DAG. A work list avoids recursion through shared scopes.
    let mut index = 0;
    while index < encoder.pending.len() {
        let (elements, flat, group_root) = encoder.pending[index];
        let instructions = encoder.instructions(elements, flat, group_root);
        encoder.fragments.push(instructions);
        index += 1;
    }
    let mut output = b"SWCD".to_vec();
    word(&mut output, crate::DOCUMENT_FORMAT_VERSION as usize);
    word(&mut output, encoder.fragments.len());
    word(&mut output, encoder.strings.len());
    for fragment in encoder.fragments {
        word(&mut output, fragment.len());
        output.extend(fragment);
    }
    output.extend(encoder.strings);
    (output, encoder.max_label)
}

#[derive(Default)]
struct Encoder<'a> {
    fragments: Vec<Vec<u8>>,
    pending: Vec<(&'a [Instruction<'a>], bool, bool)>,
    normalize_groups: bool,
    fragment_ids: FxHashMap<(usize, usize, bool, bool), usize>,
    group_records: FxHashMap<usize, usize>,
    strings: Vec<u8>,
    string_ids: FxHashMap<&'a str, (usize, usize)>,
    max_label: Option<u32>,
}

fn word(output: &mut Vec<u8>, value: usize) {
    let value = u32::try_from(value).expect("document transport exceeds u32 capacity");
    output.extend(value.to_le_bytes());
}

fn group(output: &mut Vec<u8>, id: Option<GroupId>) {
    word(output, id.map_or(0, |id| id.index() + 1));
}

impl<'a> Encoder<'a> {
    fn reference(&mut self, elements: &'a [Instruction<'a>], flat: bool) -> usize {
        self.reference_kind(elements, flat, false)
    }

    fn reference_kind(
        &mut self,
        elements: &'a [Instruction<'a>],
        flat: bool,
        group_root: bool,
    ) -> usize {
        let key = (elements.as_ptr() as usize, elements.len(), flat, group_root);
        let next_id = self.pending.len();
        *self.fragment_ids.entry(key).or_insert_with(|| {
            self.pending.push((elements, flat, group_root));
            next_id
        })
    }

    fn string(&mut self, text: &'a str) -> (usize, usize) {
        *self.string_ids.entry(text).or_insert_with(|| {
            let start = self.strings.len();
            self.strings.extend(text.as_bytes());
            (start, text.len())
        })
    }

    fn text(&mut self, output: &mut Vec<u8>, text: &'a str) {
        let (start, length) = self.string(text);
        output.push(0);
        word(output, start);
        word(output, length);
    }

    fn instructions(
        &mut self,
        elements: &'a [Instruction<'a>],
        flat: bool,
        group_root: bool,
    ) -> Vec<u8> {
        let mut output = Vec::new();
        let mut index = 0;
        while let Some(&element) = elements.get(index) {
            index += 1;
            if self.normalize_groups
                && !flat
                && !(group_root && index == 1)
                && let Some(end_offset) = element.inline_group_end()
            {
                let end = index + end_offset as usize;
                output.push(9);
                word(
                    &mut output,
                    self.reference_kind(&elements[index - 1..end], false, true),
                );
                index = end;
                continue;
            }
            if self.normalize_groups
                && !flat
                && !(group_root && index == 1)
                && let Instruction::SourceGroup(group) = element
            {
                let key = group.key();
                let next = self.pending.len();
                let reference = *self.group_records.entry(key).or_insert_with(|| {
                    self.pending
                        .push((&elements[index - 1..index], false, true));
                    next
                });
                output.push(9);
                word(&mut output, reference);
                continue;
            }
            // A flat projection retains the named condition but projects only
            // this complete indent body. Its scope end is consumed here.
            if let Instruction::StartIndentIfBreak {
                target,
                negate,
                end_offset,
            } = element
            {
                if flat && matches!(target, ConditionTarget::Current) {
                    continue;
                }
                let end = index
                    .checked_add(end_offset as usize)
                    .expect("document scope offset exceeds usize");
                output.extend([7, u8::from(negate)]);
                group(
                    &mut output,
                    match target {
                        ConditionTarget::Current => None,
                        ConditionTarget::Group(id) => Some(id),
                    },
                );
                output.push(9);
                word(&mut output, self.reference(&elements[index..end - 1], flat));
                output.extend([17, 4]);
                index = end;
                continue;
            }
            let element = if flat {
                let Some(element) = element.flattened() else {
                    continue;
                };
                element
            } else {
                element
            };
            match element {
                Instruction::Text { source, .. } => self.text(&mut output, source.as_str()),
                Instruction::NormalLine => output.extend([2, 0]),
                Instruction::SoftLine => output.extend([2, 1]),
                Instruction::NormalLiteralLine => output.extend([2, 7]),
                Instruction::SoftLiteralLine => output.extend([2, 8]),
                Instruction::HardLine => output.extend([2, 2]),
                Instruction::HardLineOnly => output.extend([2, 3]),
                Instruction::LiteralLine => output.extend([2, 4]),
                Instruction::LiteralLineOnly => output.extend([2, 6]),
                Instruction::LiteralLineAtCurrentIndent => output.extend([2, 5]),
                Instruction::Trim => output.push(27),
                Instruction::Cursor => output.push(28),
                Instruction::StartLabel(id) => {
                    self.max_label = self.max_label.max(Some(id.0));
                    output.push(29);
                    word(&mut output, id.0 as usize);
                }
                Instruction::EndLabel => output.extend([17, 29]),
                Instruction::SoftLineIfGroupBreaks(id) => {
                    output.extend([8, 1]);
                    group(&mut output, Some(id));
                    output.extend([2, 1, 17, 8]);
                }
                Instruction::TextIfBreak { source, .. }
                | Instruction::TextIfFlat { source, .. } => {
                    output.extend([
                        8,
                        u8::from(!matches!(element, Instruction::TextIfFlat { .. })),
                    ]);
                    group(&mut output, None);
                    self.text(&mut output, source.as_str());
                    output.extend([17, 8]);
                }
                Instruction::Conditional(conditional)
                | Instruction::FlatConditional(conditional) => {
                    match conditional.test {
                        Condition::Break(target) => {
                            output.push(21);
                            group(
                                &mut output,
                                match target {
                                    ConditionTarget::Current => None,
                                    ConditionTarget::Group(id) => Some(id),
                                },
                            );
                        }
                        Condition::IndentWidth(IndentRange { min, max }) => {
                            output.extend([31, min, max])
                        }
                    }
                    let flat = matches!(element, Instruction::FlatConditional(_));
                    word(
                        &mut output,
                        self.reference(conditional.yes.elements(), flat),
                    );
                    word(&mut output, self.reference(conditional.no.elements(), flat));
                }
                Instruction::LineSuffixBoundary => output.push(15),
                Instruction::IndentedLineGroup(id) => {
                    // Keep the standard group(indent(line)) scopes on the wire.
                    output.extend([3, 0]);
                    group(&mut output, Some(id));
                    output.extend([4, 2, 0, 17, 4, 17, 3]);
                }
                Instruction::StartLineSuffix { .. } => output.push(14),
                Instruction::EndLineSuffix => output.extend([17, 14]),
                Instruction::StartGroup { request, id, .. } => {
                    output.extend([
                        3,
                        u8::from(matches!(request, super::GroupRequest::Expanded)),
                    ]);
                    group(&mut output, id);
                }
                Instruction::StartGroupWithFlatWidth { .. } => {
                    output.extend([3, 0]);
                    group(&mut output, None);
                }
                Instruction::EndGroup(_) => output.extend([17, 3]),
                Instruction::StartIndent => output.push(4),
                Instruction::StartAbsoluteIndent { width } => {
                    output.push(19);
                    word(&mut output, width as usize);
                }
                Instruction::StartAbsoluteIndentPrefix(prefix) => {
                    let (start, length) = self.string(prefix.as_str());
                    output.push(32);
                    word(&mut output, start);
                    word(&mut output, length);
                }
                Instruction::StartIndentPart(part) => {
                    let (tag, count) = match part {
                        IndentPart::Remainder(used) => (33, used),
                        IndentPart::Prefix(columns) => (35, columns),
                    };
                    output.push(tag);
                    word(&mut output, count as usize);
                }
                Instruction::IndentPadding(used) => {
                    output.push(34);
                    word(&mut output, used as usize);
                }
                Instruction::StartIndentIfBreak { .. } => {
                    unreachable!("named indent scopes are encoded before projection")
                }
                Instruction::EndIndent => output.extend([17, 4]),
                Instruction::StartSpaceIndent(width) => {
                    let kind = super::RichIndentKind::SpaceIndent(width);
                    let tag = super::wire::rich_indent_tag(kind);
                    output.push(tag);
                    let count = width.map_or(0, |n| n.get() as usize);
                    if tag == 23 {
                        // Very long range prefixes use the ordinary string alignment.
                        // Only export needs to materialize these spaces.
                        word(&mut output, self.strings.len());
                        self.strings.extend(std::iter::repeat_n(b' ', count));
                    }
                    word(&mut output, count);
                }
                Instruction::StartAlignText(prefix) => {
                    let (start, length) = self.string(prefix.source);
                    output.push(23);
                    word(&mut output, start);
                    word(&mut output, length);
                }
                Instruction::StartDedent => output.push(24),
                Instruction::StartMarkRoot => output.push(25),
                Instruction::StartDedentToRoot => output.push(26),
                Instruction::EndRichIndent(kind) => {
                    output.extend([17, super::wire::rich_indent_tag(kind)])
                }
                Instruction::StartAlign { width } => {
                    output.push(6);
                    word(&mut output, width as usize);
                }
                Instruction::EndAlign { .. } => output.extend([17, 6]),
                Instruction::StartFill => output.push(11),
                Instruction::EndFill => output.extend([17, 11]),
                Instruction::StartFillPart { .. } => output.push(12),
                Instruction::EndFillPart => output.extend([17, 12]),
                Instruction::Fragment { elements, .. } => {
                    output.push(9);
                    word(&mut output, self.reference(elements.get(), false));
                }
                Instruction::FlatFragment { elements, .. } => {
                    output.push(9);
                    word(&mut output, self.reference(elements.get(), true));
                }
                Instruction::CompactGroup(group) => {
                    output.push(10);
                    word(&mut output, group.stored_states().len() + 1);
                    for fragment in group.expanded_states() {
                        word(&mut output, self.reference(fragment.elements(), false));
                    }
                }
                Instruction::SourceGroup(data) => {
                    output.extend([
                        22,
                        2 | u8::from(matches!(data.request(), super::GroupRequest::Expanded)),
                    ]);
                    group(&mut output, data.id());
                    word(
                        &mut output,
                        self.reference(data.primary().elements(), false),
                    );
                    word(&mut output, data.stored_states().len());
                    for state in data.expanded_states() {
                        word(&mut output, self.reference(state.elements(), false));
                    }
                }
                Instruction::BreakParent => output.push(16),
            }
        }
        output
    }
}
