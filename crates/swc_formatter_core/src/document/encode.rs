//! Compact, versioned document transport. No Rust pointers cross the bridge.
//!
//! Header: `SWCD`, version u32, fragment count u32, string-pool length u32.
//! Then (byte length u32, instructions) per fragment, followed by UTF-8 strings.
//! An optional label table follows the string pool. Its byte length excludes
//! the length word itself, followed by a nonzero count and length-prefixed
//! opaque records in label ID order. Integers are little endian.
use rustc_hash::{FxBuildHasher, FxHashMap};

use super::{
    Condition, ConditionTarget, Doc, DocumentBufferError, Fragment, Group, GroupId, IndentRange,
    Instruction, instruction::IndentPart,
};

pub(crate) fn encode(document: Doc<'_>) -> Vec<u8> {
    let (mut output, _) = encode_layout(&document, &[], Some(document.label_data.len()));
    output.extend_from_slice(document.label_data);
    output
}

pub(super) fn encode_with_label_data<'a>(
    document: Doc<'a>,
    records: &[impl AsRef<[u8]>],
    exports: &[Fragment<'a>],
) -> Result<Vec<u8>, DocumentBufferError> {
    let count = u32::try_from(records.len()).map_err(|_| DocumentBufferError::LimitExceeded)?;
    let (mut output, max_label) = encode_layout(&document, exports, None);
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
    let length = output.len() - start - 4;
    patch_word(&mut output, start, length);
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

fn encode_layout<'a>(
    document: &Doc<'a>,
    exports: &[Fragment<'a>],
    tail_len: Option<usize>,
) -> (Vec<u8>, Option<u32>) {
    let root = document.root.elements();
    // Estimate distinct strings from the root instruction count. Bound the
    // initial reservation for long documents with repetitive or no text.
    let capacity = (root.len() / 16).min(1024);
    let mut encoder = Encoder {
        pending: Vec::new(),
        normalize_groups: document.root.has_source_groups()
            || exports.iter().any(|f| f.has_source_groups()),
        fragment_ids: FxHashMap::default(),
        group_records: FxHashMap::default(),
        strings: Vec::with_capacity(capacity * 16),
        string_ids: FxHashMap::with_capacity_and_hasher(capacity, FxBuildHasher),
        short_string_ids: FxHashMap::with_capacity_and_hasher(capacity / 4, FxBuildHasher),
        ascii_offsets: [u32::MAX; 128],
        max_label: None,
    };
    encoder.reference(root, false);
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

    // Allow for the header, the root length and two words per root
    // instruction. Shared children grow the same buffer as needed.
    let mut output = Vec::with_capacity(20 + root.len() * 8);
    output.extend_from_slice(b"SWCD");
    word(&mut output, crate::DOCUMENT_FORMAT_VERSION as usize);
    output.extend([0; 8]);

    // Walk the fragment DAG in wire order, filling each length once its
    // instructions have been written. New references extend the work list.
    let mut index = 0;
    while let Some(&(elements, flat, group_root)) = encoder.pending.get(index) {
        let start = output.len();
        output.extend([0; 4]);
        encoder.instructions(&mut output, elements, flat, group_root);
        let length = output.len() - start - 4;
        patch_word(&mut output, start, length);
        index += 1;
    }
    patch_word(&mut output, 8, index);
    patch_word(&mut output, 12, encoder.strings.len());
    // With a known label tail, the exact final size is available here.
    // Dynamically supplied records can still grow the buffer as needed.
    if let Some(len) = tail_len {
        output.reserve_exact(encoder.strings.len() + len);
    }
    output.extend_from_slice(&encoder.strings);
    (output, encoder.max_label)
}

struct Encoder<'a> {
    pending: Vec<(&'a [Instruction<'a>], bool, bool)>,
    normalize_groups: bool,
    fragment_ids: FxHashMap<(usize, usize, bool, bool), usize>,
    group_records: FxHashMap<usize, usize>,
    strings: Vec<u8>,
    string_ids: FxHashMap<&'a str, u32>,
    short_string_ids: FxHashMap<u64, u32>,
    // A nonempty string starts before the u32 limit on the pool length.
    ascii_offsets: [u32; 128],
    max_label: Option<u32>,
}

fn checked_word(value: usize) -> u32 {
    u32::try_from(value).expect("document transport exceeds u32 capacity")
}

fn patch_word(output: &mut [u8], offset: usize, value: usize) {
    output[offset..offset + 4].copy_from_slice(&checked_word(value).to_le_bytes());
}

fn word(output: &mut Vec<u8>, value: usize) {
    output.extend(checked_word(value).to_le_bytes());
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

    #[inline(always)]
    fn string_offset(&mut self, text: &'a str) -> u32 {
        // Single-byte UTF-8 strings are ASCII. Keep punctuation in the same
        // pool and insertion order without hashing it on every reference.
        if let [byte] = *text.as_bytes() {
            let offset = &mut self.ascii_offsets[usize::from(byte)];
            if *offset == u32::MAX {
                *offset = checked_word(self.strings.len());
                self.strings.push(byte);
            }
            return *offset;
        }
        let insert = || {
            let start = checked_word(self.strings.len());
            self.strings.extend_from_slice(text.as_bytes());
            start
        };
        if text.len() <= 8 {
            // UTF-8 cannot contain 0xff. Padding with it distinguishes shorter
            // strings even when they end in zero bytes.
            let mut bytes = [u8::MAX; 8];
            bytes[..text.len()].copy_from_slice(text.as_bytes());
            let key = u64::from_ne_bytes(bytes);
            *self.short_string_ids.entry(key).or_insert_with(insert)
        } else {
            *self.string_ids.entry(text).or_insert_with(insert)
        }
    }

    #[inline(always)]
    fn text(&mut self, output: &mut Vec<u8>, tag: u8, text: &'a str) {
        let start = self.string_offset(text);
        let length = checked_word(text.len());
        let mut entry = [0; 9];
        entry[0] = tag;
        entry[1..5].copy_from_slice(&start.to_le_bytes());
        entry[5..].copy_from_slice(&length.to_le_bytes());
        output.extend_from_slice(&entry);
    }

    fn instructions(
        &mut self,
        output: &mut Vec<u8>,
        elements: &'a [Instruction<'a>],
        flat: bool,
        group_root: bool,
    ) {
        let mut index = 0;
        while let Some(&element) = elements.get(index) {
            index += 1;
            // Plain text needs neither group normalization nor projection.
            if let Instruction::Text { source, .. } = element {
                self.text(output, 0, source.as_str());
                continue;
            }
            if self.normalize_groups
                && !flat
                && !(group_root && index == 1)
                && let Some(end_offset) = element.inline_group_end()
            {
                let end = index + end_offset as usize;
                output.push(9);
                word(
                    output,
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
                word(output, reference);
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
                Instruction::Text { source, .. } => self.text(output, 0, source.as_str()),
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
                    word(output, id.0 as usize);
                }
                Instruction::EndLabel => output.extend([17, 29]),
                Instruction::SoftLineIfGroupBreaks(id) => {
                    output.extend([8, 1]);
                    group(output, Some(id));
                    output.extend([2, 1, 17, 8]);
                }
                Instruction::TextIfBreak { source, .. }
                | Instruction::TextIfFlat { source, .. } => {
                    output.extend([
                        8,
                        u8::from(!matches!(element, Instruction::TextIfFlat { .. })),
                    ]);
                    group(output, None);
                    self.text(output, 0, source.as_str());
                    output.extend([17, 8]);
                }
                Instruction::Conditional(conditional)
                | Instruction::FlatConditional(conditional) => {
                    match conditional.test {
                        Condition::Break(target) => {
                            output.push(21);
                            group(
                                output,
                                match target {
                                    ConditionTarget::Current => None,
                                    ConditionTarget::Group(id) => Some(id),
                                },
                            );
                        }
                        Condition::IndentWidth(IndentRange { min, max }) => {
                            output.extend([31, min, max])
                        }
                        Condition::MeasuredBreak(ids) => {
                            output.push(36);
                            word(output, ids.get().len());
                            for &id in ids.get() {
                                group(output, Some(id));
                            }
                        }
                    }
                    let flat = matches!(element, Instruction::FlatConditional(_));
                    word(output, self.reference(conditional.yes.elements(), flat));
                    word(output, self.reference(conditional.no.elements(), flat));
                }
                Instruction::LineSuffixBoundary => output.push(15),
                Instruction::IndentedLineGroup(id) => {
                    // Keep the standard group(indent(line)) scopes on the wire.
                    output.extend([3, 0]);
                    group(output, Some(id));
                    output.extend([4, 2, 0, 17, 4, 17, 3]);
                }
                Instruction::StartLineSuffix { .. } => output.push(14),
                Instruction::EndLineSuffix => output.extend([17, 14]),
                Instruction::StartGroup { request, id, .. } => {
                    output.extend([
                        3,
                        u8::from(matches!(request, super::GroupRequest::Expanded)),
                    ]);
                    group(output, id);
                }
                Instruction::StartGroupWithFlatWidth { .. } => {
                    output.extend([3, 0]);
                    group(output, None);
                }
                Instruction::EndGroup(_) => output.extend([17, 3]),
                Instruction::StartIndent => output.push(4),
                Instruction::StartAbsoluteIndent { width } => {
                    output.push(19);
                    word(output, width as usize);
                }
                Instruction::StartAbsoluteIndentPrefix(prefix) => {
                    self.text(output, 32, prefix.as_str());
                }
                Instruction::StartIndentPart(part) => {
                    let (tag, count) = match part {
                        IndentPart::Remainder(used) => (33, used),
                        IndentPart::Prefix(columns) => (35, columns),
                    };
                    output.push(tag);
                    word(output, count as usize);
                }
                Instruction::IndentPadding(used) => {
                    output.push(34);
                    word(output, used as usize);
                }
                // Projection already skipped current-mode indent conditions. Keep
                // named conditions and project their body as its own fragment.
                Instruction::StartIndentIfBreak {
                    target,
                    negate,
                    end_offset,
                } => {
                    let end = index
                        .checked_add(end_offset as usize)
                        .expect("document scope offset exceeds usize");
                    output.extend([7, u8::from(negate)]);
                    group(
                        output,
                        match target {
                            ConditionTarget::Current => None,
                            ConditionTarget::Group(id) => Some(id),
                        },
                    );
                    output.push(9);
                    word(output, self.reference(&elements[index..end - 1], flat));
                    output.extend([17, 4]);
                    index = end;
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
                        word(output, self.strings.len());
                        self.strings.extend(std::iter::repeat_n(b' ', count));
                    }
                    word(output, count);
                }
                Instruction::StartAlignText(prefix) => {
                    self.text(output, 23, prefix.source);
                }
                Instruction::StartDedent => output.push(24),
                Instruction::StartMarkRoot => output.push(25),
                Instruction::StartDedentToRoot => output.push(26),
                Instruction::EndRichIndent(kind) => {
                    output.extend([17, super::wire::rich_indent_tag(kind)])
                }
                Instruction::StartAlign { width } => {
                    output.push(6);
                    word(output, width as usize);
                }
                Instruction::EndAlign { .. } => output.extend([17, 6]),
                Instruction::StartFill => output.push(11),
                Instruction::EndFill => output.extend([17, 11]),
                Instruction::StartFillPart { .. } => output.push(12),
                Instruction::EndFillPart => output.extend([17, 12]),
                Instruction::Fragment { elements, .. } => {
                    output.push(9);
                    word(output, self.reference(elements.get(), false));
                }
                Instruction::FlatFragment { elements, .. } => {
                    output.push(9);
                    word(output, self.reference(elements.get(), true));
                }
                Instruction::CompactGroup(group) => {
                    output.push(10);
                    word(output, group.stored_states().len() + 1);
                    for fragment in group.expanded_states() {
                        word(output, self.reference(fragment.elements(), false));
                    }
                }
                Instruction::SourceGroup(data) => {
                    output.extend([
                        22,
                        2 | u8::from(matches!(data.request(), super::GroupRequest::Expanded)),
                    ]);
                    group(output, data.id());
                    word(output, self.reference(data.primary().elements(), false));
                    word(output, data.stored_states().len());
                    for state in data.expanded_states() {
                        word(output, self.reference(state.elements(), false));
                    }
                }
                Instruction::BreakParent => output.push(16),
            }
        }
    }
}
