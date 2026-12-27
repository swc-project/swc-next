//! Checked decoding of the versioned document transport.
use std::{
    collections::{HashMap, hash_map::Entry},
    fmt,
    hash::BuildHasher,
    num::NonZeroU32,
    ops::Range,
};
use swc_next_allocator::{Allocator, vec::ArenaVec};

use super::{
    AlignText, BreakEffect, Condition, ConditionTarget, Conditional, Doc, Fragment, Group, GroupId,
    GroupRequest, IndentRange, Instruction, LabelId, RichIndentKind,
    facts::{Facts, ScopeFacts},
    instruction::IndentPart,
    text::Text,
    thin::ThinStr,
    wire,
};
use crate::IndentWidth;

/// An invalid, unsupported, or resource-limited document buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentBufferError {
    /// The buffer does not describe a valid supported document.
    InvalidDocument,
    /// The document format version is not supported.
    UnsupportedVersion(u32),
    /// The buffer size or decoding work exceeds a supported limit.
    LimitExceeded,
}

impl fmt::Display for DocumentBufferError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDocument => f.write_str("invalid document buffer"),
            Self::UnsupportedVersion(version) => {
                write!(f, "unsupported document version {version}")
            }
            Self::LimitExceeded => f.write_str("document buffer limit exceeded"),
        }
    }
}

impl std::error::Error for DocumentBufferError {}

type Result<T> = std::result::Result<T, DocumentBufferError>;

#[derive(Debug)]
enum Op {
    Text(u32, u32),
    IndentPadding(u32),
    Line(u8),
    Start(ScopeStart),
    End,
    Ref(u32),
    Choices(Range<u32>),
    Group {
        expanded: bool,
        id: u32,
        children: Range<u32>,
    },
    IfBreak(u32, u32, u32),
    IfIndentWidth(IndentRange, u32, u32),
    Simple(u8),
}

#[derive(Debug)]
enum ScopeStart {
    Group { expanded: bool, id: u32 },
    Indent,
    Align(u32),
    IndentIfBreak { id: u32, negate: bool },
    IfBreak { broken: bool, id: u32 },
    Fill,
    FillPart,
    Suffix,
    AbsoluteIndent(u32),
    AbsoluteIndentPrefix(u32, u32),
    IndentPart(IndentPart),
    AlignText(u32, u32),
    RichIndent(RichIndentKind),
    Label(LabelId),
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn byte(&mut self) -> Result<u8> {
        let b = *self
            .bytes
            .get(self.at)
            .ok_or(DocumentBufferError::InvalidDocument)?;
        self.at += 1;
        Ok(b)
    }

    fn word(&mut self) -> Result<u32> {
        let end = self
            .at
            .checked_add(4)
            .ok_or(DocumentBufferError::InvalidDocument)?;
        let bytes = self
            .bytes
            .get(self.at..end)
            .ok_or(DocumentBufferError::InvalidDocument)?;
        self.at = end;
        Ok(u32::from_le_bytes(
            bytes
                .try_into()
                .map_err(|_| DocumentBufferError::InvalidDocument)?,
        ))
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        let end = self
            .at
            .checked_add(len)
            .ok_or(DocumentBufferError::InvalidDocument)?;
        let slice = self
            .bytes
            .get(self.at..end)
            .ok_or(DocumentBufferError::InvalidDocument)?;
        self.at = end;
        Ok(slice)
    }
}

fn label_count(data: &[u8]) -> Result<Option<u32>> {
    if data.is_empty() {
        return Ok(None);
    }
    let mut reader = Reader { bytes: data, at: 0 };
    if reader.word()? as usize != data.len() - reader.at {
        return Err(DocumentBufferError::InvalidDocument);
    }
    let count = reader.word()?;
    if count == 0 || count as usize > (data.len() - reader.at) / 4 {
        return Err(DocumentBufferError::InvalidDocument);
    }
    for _ in 0..count {
        let len = reader.word()? as usize;
        reader.take(len)?;
    }
    if reader.at != data.len() {
        return Err(DocumentBufferError::InvalidDocument);
    }
    Ok(Some(count))
}

struct ParseState {
    fragment_count: usize,
    scopes: Vec<u8>,
    max_label: Option<u32>,
    // Keep all edges in wire order. Graph traversal and variable-length
    // instructions can then share the same validated fragment IDs.
    references: Vec<u32>,
    ops: Vec<Op>,
}

impl ParseState {
    fn reference(&mut self, r: &mut Reader<'_>) -> Result<u32> {
        let id = r.word()?;
        if id as usize >= self.fragment_count {
            return Err(DocumentBufferError::InvalidDocument);
        }
        self.references.push(id);
        Ok(id)
    }

    fn reference_list(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let n = r.word()? as usize;
        if n == 0 || n > (r.bytes.len() - r.at) / 4 {
            return Err(DocumentBufferError::InvalidDocument);
        }
        for _ in 0..n {
            self.reference(r)?;
        }
        Ok(())
    }

    fn reference_offset(&self) -> u32 {
        // Every reference consumes four bytes of a u32-sized input.
        self.references.len() as u32
    }
}

struct ParsedFragment {
    ops: Range<usize>,
    children: Range<usize>,
}

// A table entry can be larger than the length word that represents an
// empty fragment. Its allocation can exceed isize::MAX on 32-bit hosts.
pub(super) fn fragment_table<T>(count: usize) -> Result<Vec<T>> {
    let mut table = Vec::new();
    table
        .try_reserve_exact(count)
        .map_err(|_| DocumentBufferError::LimitExceeded)?;
    Ok(table)
}

fn parse_fragment(bytes: &[u8], state: &mut ParseState) -> Result<ParsedFragment> {
    let mut r = Reader { bytes, at: 0 };
    let ops_start = state.ops.len();
    let children_start = state.references.len();
    debug_assert!(state.scopes.is_empty());
    while r.at < bytes.len() {
        let tag = r.byte()?;
        let op = match tag {
            0 => Op::Text(r.word()?, r.word()?),
            2 => {
                let kind = r.byte()?;
                if !matches!(kind, 0..=8) {
                    return Err(DocumentBufferError::InvalidDocument);
                }
                Op::Line(kind)
            }
            3 | 8 => {
                let flag = r.byte()?;
                if flag > 1 {
                    return Err(DocumentBufferError::InvalidDocument);
                }
                let id = r.word()?;
                state.scopes.push(tag);
                Op::Start(if tag == 3 {
                    ScopeStart::Group {
                        expanded: flag != 0,
                        id,
                    }
                } else {
                    ScopeStart::IfBreak {
                        broken: flag != 0,
                        id,
                    }
                })
            }
            4 | 11 | 12 | 14 => {
                state.scopes.push(tag);
                Op::Start(match tag {
                    4 => ScopeStart::Indent,
                    11 => ScopeStart::Fill,
                    12 => ScopeStart::FillPart,
                    14 => ScopeStart::Suffix,
                    _ => unreachable!(),
                })
            }
            7 => {
                let flags = r.byte()?;
                if flags & !1 != 0 {
                    return Err(DocumentBufferError::InvalidDocument);
                }
                let id = r.word()?;
                state.scopes.push(tag);
                Op::Start(ScopeStart::IndentIfBreak {
                    id,
                    negate: flags != 0,
                })
            }
            6 | 19 | 30 | 33 | 35 => {
                let value = r.word()?;
                state.scopes.push(tag);
                Op::Start(match tag {
                    6 => ScopeStart::Align(value),
                    19 => ScopeStart::AbsoluteIndent(value),
                    33 => ScopeStart::IndentPart(IndentPart::Remainder(value)),
                    35 => ScopeStart::IndentPart(IndentPart::Prefix(value)),
                    30 if value > wire::MAX_SPACE_INDENT => {
                        return Err(DocumentBufferError::LimitExceeded);
                    }
                    30 => {
                        ScopeStart::RichIndent(RichIndentKind::SpaceIndent(NonZeroU32::new(value)))
                    }
                    _ => unreachable!(),
                })
            }
            9 => Op::Ref(state.reference(&mut r)?),
            10 => {
                let start = state.reference_offset();
                state.reference_list(&mut r)?;
                Op::Choices(start..state.reference_offset())
            }
            22 => {
                let flags = r.byte()?;
                if flags & !3 != 0 {
                    return Err(DocumentBufferError::InvalidDocument);
                }
                let id = r.word()?;
                let start = state.reference_offset();
                state.reference(&mut r)?;
                if flags & 2 != 0 {
                    state.reference_list(&mut r)?;
                }
                Op::Group {
                    expanded: flags & 1 != 0,
                    id,
                    children: start..state.reference_offset(),
                }
            }
            23 | 32 => {
                let start = r.word()?;
                let len = r.word()?;
                state.scopes.push(tag);
                Op::Start(if tag == 23 {
                    ScopeStart::AlignText(start, len)
                } else {
                    ScopeStart::AbsoluteIndentPrefix(start, len)
                })
            }
            24..=26 => {
                state.scopes.push(tag);
                Op::Start(ScopeStart::RichIndent(
                    wire::rich_indent_kind(tag).ok_or(DocumentBufferError::InvalidDocument)?,
                ))
            }
            34 => Op::IndentPadding(r.word()?),
            15 | 16 | 27 | 28 => Op::Simple(tag),
            29 => {
                state.scopes.push(tag);
                let id = r.word()?;
                state.max_label = state.max_label.max(Some(id));
                Op::Start(ScopeStart::Label(LabelId(id)))
            }
            17 => {
                let end = r.byte()?;
                let start = state
                    .scopes
                    .pop()
                    .ok_or(DocumentBufferError::InvalidDocument)?;
                if start != end && !(end == 4 && matches!(start, 7 | 19 | 32 | 33 | 35)) {
                    return Err(DocumentBufferError::InvalidDocument);
                }
                Op::End
            }
            31 => {
                let min = r.byte()?;
                let max = r.byte()?;
                if min > max || max > IndentWidth::MAX {
                    return Err(DocumentBufferError::InvalidDocument);
                }
                Op::IfIndentWidth(
                    IndentRange { min, max },
                    state.reference(&mut r)?,
                    state.reference(&mut r)?,
                )
            }
            21 => Op::IfBreak(
                r.word()?,
                state.reference(&mut r)?,
                state.reference(&mut r)?,
            ),
            _ => return Err(DocumentBufferError::InvalidDocument),
        };
        state.ops.push(op);
    }
    if !state.scopes.is_empty() {
        return Err(DocumentBufferError::InvalidDocument);
    }
    Ok(ParsedFragment {
        ops: ops_start..state.ops.len(),
        children: children_start..state.references.len(),
    })
}

fn order(fragments: &[ParsedFragment], references: &[u32]) -> Result<Vec<usize>> {
    let count = fragments.len();
    if references.is_empty() {
        return Ok((0..count).collect());
    }
    let mut stack = Vec::new();
    let mut state = vec![0u8; count];
    let mut result = Vec::with_capacity(count);
    for id in 0..count {
        if state[id] != 0 {
            continue;
        }
        stack.push((id, fragments[id].children.clone()));
        state[id] = 1;
        while let Some((id, next)) = stack.last_mut() {
            let Some(child) = next.next() else {
                state[*id] = 2;
                result.push(*id);
                stack.pop();
                continue;
            };
            let child = references[child] as usize;
            match state[child] {
                0 => {
                    state[child] = 1;
                    stack.push((child, fragments[child].children.clone()));
                }
                1 => return Err(DocumentBufferError::InvalidDocument),
                _ => {}
            }
        }
    }
    Ok(result)
}

#[derive(Clone, Copy, Default)]
enum FillPosition {
    // The common valid-owner case uses the zero discriminant.
    Body,
    #[default]
    Outside,
    Part,
}

struct Context<'a> {
    elements: ArenaVec<'a, Instruction<'a>>,
    facts: Facts,
    requires_fill: bool,
    fill: FillPosition,
}

impl<'a> Context<'a> {
    fn new(allocator: &'a Allocator, capacity: usize) -> Self {
        Self {
            elements: ArenaVec::with_capacity_in(capacity, allocator),
            facts: Facts::default(),
            requires_fill: false,
            fill: FillPosition::Outside,
        }
    }

    #[inline(always)]
    fn push(&mut self, element: Instruction<'a>) {
        self.facts.observe(element);
        self.elements.push(element);
    }

    // Balanced child fragments can require an enclosing Fill body, but cannot
    // borrow an owner whose current part is already open.
    fn require_fill_body(&mut self, required: bool) -> Result<()> {
        if required {
            match self.fill {
                FillPosition::Outside => self.requires_fill = true,
                FillPosition::Body => {}
                FillPosition::Part => return Err(DocumentBufferError::InvalidDocument),
            }
        }
        Ok(())
    }

    fn append_fragment(&mut self, fragment: Fragment<'a>, requires_fill: bool) -> Result<()> {
        self.require_fill_body(requires_fill)?;
        self.push(Instruction::fragment(fragment));
        Ok(())
    }

    fn finish(self) -> (Fragment<'a>, bool) {
        // References are interned by slice identity. Even a nonempty wire
        // fragment can emit no instructions, for example an empty align(0).
        if self.elements.is_empty() {
            return (Fragment::empty(), self.requires_fill);
        }
        let summary = self.facts.scope.finish(&self.elements);
        (
            Fragment::new(self.elements.into_bump_slice(), summary),
            self.requires_fill,
        )
    }
}

enum ScopeFrame<'a> {
    Group {
        start: usize,
        outer: ScopeFacts,
    },
    Indent,
    Align {
        width: u32,
    },
    IndentIfBreak {
        start: usize,
    },
    IfBreak {
        broken: bool,
        id: u32,
        outer: Context<'a>,
    },
    Fill {
        outer: FillPosition,
    },
    FillPart {
        start: usize,
        outer: FillPosition,
    },
    Suffix {
        start: usize,
        outer_fill: FillPosition,
        outer_requires_fill: bool,
    },
    AbsoluteIndent,
    RichIndent(RichIndentKind),
    Label,
}

fn group(ids: &mut HashMap<u32, GroupId>, id: u32) -> Result<Option<GroupId>> {
    if id == 0 {
        return Ok(None);
    }
    if let Some(id) = ids.get(&id) {
        return Ok(Some(*id));
    }
    let next = u32::try_from(ids.len())
        .map_err(|_| DocumentBufferError::InvalidDocument)?
        .checked_add(1)
        .ok_or(DocumentBufferError::InvalidDocument)?;
    let mapped = GroupId(NonZeroU32::new(next).ok_or(DocumentBufferError::InvalidDocument)?);
    ids.insert(id, mapped);
    Ok(Some(mapped))
}

fn target(ids: &mut HashMap<u32, GroupId>, id: u32) -> Result<ConditionTarget> {
    Ok(match group(ids, id)? {
        Some(id) => ConditionTarget::Group(id),
        None => ConditionTarget::Current,
    })
}

fn offset(n: usize) -> Result<u32> {
    u32::try_from(n).map_err(|_| DocumentBufferError::InvalidDocument)
}

fn make_conditional<'a>(
    allocator: &'a Allocator,
    context: &mut Context<'a>,
    test: Condition,
    yes: (Fragment<'a>, bool),
    no: (Fragment<'a>, bool),
) -> Result<()> {
    context.require_fill_body(yes.1 || no.1)?;
    if matches!(test, Condition::Break(ConditionTarget::Current)) {
        let text = match (yes.0.elements(), no.0.elements()) {
            ([Instruction::Text { source, width }], []) => Some(Instruction::text_if_break(
                Text::from_parts(*source, *width),
            )),
            ([], [Instruction::Text { source, width }]) => Some(Instruction::TextIfFlat {
                source: *source,
                width: *width,
            }),
            _ => None,
        };
        if let Some(text) = text {
            context.push(text);
            return Ok(());
        }
    }
    let conditional = allocator.alloc(Conditional {
        test,
        yes: yes.0,
        no: no.0,
    });
    context.push(Instruction::Conditional(conditional));
    Ok(())
}

struct TextCache<'a> {
    slots: Vec<Option<(u64, Text<'a>)>>,
    overflow: HashMap<u64, Text<'a>>,
}

impl<'a> TextCache<'a> {
    fn new(ops: usize, pool_len: usize) -> Self {
        // Bound storage even for a single long literal or a repetitive document.
        let capacity = ops.min(pool_len).min(2048).next_power_of_two();
        Self {
            slots: vec![None; capacity],
            overflow: HashMap::new(),
        }
    }

    fn get(
        &mut self,
        pool: &'a [u8],
        budget: &mut usize,
        start: u32,
        len: u32,
    ) -> Result<Text<'a>> {
        let key = (u64::from(start) << 32) | u64::from(len);
        let mask = self.slots.len() - 1;
        let index = rustc_hash::FxBuildHasher.hash_one(key) as usize & mask;
        let slot = &mut self.slots[index];
        // Keep the first range in each slot. Collisions stay in the map so
        // every distinct range is charged against the budget exactly once.
        let mut decode = || pool_string(pool, budget, start, len).map(Text::new);
        match slot {
            Some((stored, text)) if *stored == key => Ok(*text),
            None => {
                let text = decode()?;
                *slot = Some((key, text));
                Ok(text)
            }
            Some(_) => match self.overflow.entry(key) {
                Entry::Occupied(entry) => Ok(*entry.get()),
                Entry::Vacant(entry) => Ok(*entry.insert(decode()?)),
            },
        }
    }
}

struct StringCache<'a> {
    texts: TextCache<'a>,
    prefixes: HashMap<(u32, u32), &'a AlignText<'a>>,
    indent_prefixes: HashMap<(u32, u32), ThinStr<'a>>,
    budget: usize,
}

// Charge distinct pool ranges before validating UTF-8 or measuring a prefix.
fn pool_string<'a>(pool: &'a [u8], budget: &mut usize, start: u32, len: u32) -> Result<&'a str> {
    let start = start as usize;
    let end = start
        .checked_add(len as usize)
        .ok_or(DocumentBufferError::InvalidDocument)?;
    let bytes = pool
        .get(start..end)
        .ok_or(DocumentBufferError::InvalidDocument)?;
    *budget = budget
        .checked_sub(len as usize)
        .ok_or(DocumentBufferError::LimitExceeded)?;
    std::str::from_utf8(bytes).map_err(|_| DocumentBufferError::InvalidDocument)
}

struct BuildState<'a> {
    ids: HashMap<u32, GroupId>,
    strings: StringCache<'a>,
    frames: Vec<ScopeFrame<'a>>,
}

fn build<'a>(
    allocator: &'a Allocator,
    ops: &[Op],
    references: &[u32],
    pool: &'a [u8],
    built: &[Option<(Fragment<'a>, bool)>],
    state: &mut BuildState<'a>,
) -> Result<(Fragment<'a>, bool)> {
    let resolve = |id: u32| built[id as usize].ok_or(DocumentBufferError::InvalidDocument);
    let children = |range: &Range<u32>| &references[range.start as usize..range.end as usize];
    // A reference-only fragment shares its target, including any enclosing fill requirement.
    if let [Op::Ref(id)] = ops {
        return resolve(*id);
    }
    let BuildState {
        ids,
        strings,
        frames,
    } = state;
    let StringCache {
        texts,
        prefixes,
        indent_prefixes,
        budget: text_budget,
    } = strings;
    // Most operations emit one instruction. Only reserve for this fragment,
    // as inline conditional branches have their own contexts.
    let mut context = Context::new(allocator, ops.len());
    debug_assert!(frames.is_empty());
    let empty = (Fragment::empty(), false);
    for op in ops {
        match op {
            Op::Text(start, len) => {
                let text = texts.get(pool, text_budget, *start, *len)?;
                context.push(Instruction::text(text));
            }
            Op::IndentPadding(used) => context.push(Instruction::IndentPadding(*used)),
            Op::Line(kind) => {
                let element = match kind {
                    0 => Instruction::NormalLine,
                    1 => Instruction::SoftLine,
                    2 => Instruction::HardLine,
                    3 => Instruction::HardLineOnly,
                    4 => Instruction::LiteralLine,
                    5 => Instruction::LiteralLineAtCurrentIndent,
                    6 => Instruction::LiteralLineOnly,
                    7 => Instruction::NormalLiteralLine,
                    8 => Instruction::SoftLiteralLine,
                    _ => return Err(DocumentBufferError::InvalidDocument),
                };
                context.push(element);
            }
            Op::Start(scope) => {
                let start = context.elements.len();
                let frame = match *scope {
                    ScopeStart::Label(id) => {
                        context.push(Instruction::StartLabel(id));
                        ScopeFrame::Label
                    }
                    ScopeStart::Group { expanded, id } => {
                        let outer = context.facts.begin_group();
                        context.push(Instruction::StartGroup {
                            request: GroupRequest::from(expanded),
                            effect: BreakEffect::default(),
                            id: group(ids, id)?,
                            end_offset: 0,
                        });
                        ScopeFrame::Group { start, outer }
                    }
                    ScopeStart::Indent => {
                        context.push(Instruction::StartIndent);
                        ScopeFrame::Indent
                    }
                    ScopeStart::Align(width) => {
                        if width != 0 {
                            context.push(Instruction::StartAlign { width });
                        }
                        ScopeFrame::Align { width }
                    }
                    ScopeStart::IndentIfBreak { id, negate } => {
                        context.push(Instruction::StartIndentIfBreak {
                            target: target(ids, id)?,
                            negate,
                            end_offset: 0,
                        });
                        ScopeFrame::IndentIfBreak { start }
                    }
                    ScopeStart::IfBreak { broken, id } => {
                        let outer = std::mem::replace(&mut context, Context::new(allocator, 0));
                        ScopeFrame::IfBreak { broken, id, outer }
                    }
                    ScopeStart::Fill => {
                        let outer = std::mem::replace(&mut context.fill, FillPosition::Body);
                        context.push(Instruction::StartFill);
                        ScopeFrame::Fill { outer }
                    }
                    ScopeStart::FillPart => {
                        context.require_fill_body(true)?;
                        let outer = std::mem::replace(&mut context.fill, FillPosition::Part);
                        context.push(Instruction::StartFillPart { end_offset: 0 });
                        ScopeFrame::FillPart { start, outer }
                    }
                    ScopeStart::Suffix => {
                        let outer_fill =
                            std::mem::replace(&mut context.fill, FillPosition::Outside);
                        let outer_requires_fill = context.requires_fill;
                        context.requires_fill = false;
                        context.push(Instruction::StartLineSuffix { end_offset: 0 });
                        ScopeFrame::Suffix {
                            start,
                            outer_fill,
                            outer_requires_fill,
                        }
                    }
                    ScopeStart::AlignText(start, len) => {
                        let key = (start, len);
                        let text = if let Some(text) = prefixes.get(&key) {
                            *text
                        } else {
                            let source = pool_string(pool, text_budget, start, len)?;
                            let text = &*allocator.alloc(AlignText {
                                source,
                                width: crate::measure_text_width(source),
                            });
                            prefixes.insert(key, text);
                            text
                        };
                        context.push(Instruction::StartAlignText(text));
                        ScopeFrame::RichIndent(RichIndentKind::AlignText)
                    }
                    ScopeStart::RichIndent(kind) => {
                        context.push(match kind {
                            RichIndentKind::Dedent => Instruction::StartDedent,
                            RichIndentKind::MarkRoot => Instruction::StartMarkRoot,
                            RichIndentKind::DedentToRoot => Instruction::StartDedentToRoot,
                            RichIndentKind::SpaceIndent(width) => {
                                Instruction::StartSpaceIndent(width)
                            }
                            RichIndentKind::AlignText => {
                                return Err(DocumentBufferError::InvalidDocument);
                            }
                        });
                        ScopeFrame::RichIndent(kind)
                    }
                    ScopeStart::AbsoluteIndentPrefix(start, len) => {
                        let key = (start, len);
                        let prefix = if let Some(prefix) = indent_prefixes.get(&key) {
                            *prefix
                        } else {
                            let source = pool_string(pool, text_budget, start, len)?;
                            if !super::indent::valid_prefix(source) {
                                return Err(DocumentBufferError::InvalidDocument);
                            }
                            let prefix = ThinStr::new(source);
                            indent_prefixes.insert(key, prefix);
                            prefix
                        };
                        context.push(Instruction::StartAbsoluteIndentPrefix(prefix));
                        ScopeFrame::Indent
                    }
                    ScopeStart::IndentPart(part) => {
                        context.push(Instruction::StartIndentPart(part));
                        ScopeFrame::Indent
                    }
                    ScopeStart::AbsoluteIndent(width) => {
                        context.push(Instruction::StartAbsoluteIndent { width });
                        ScopeFrame::AbsoluteIndent
                    }
                };
                frames.push(frame);
            }
            Op::End => {
                // Parsing has already checked matching wire scope tags.
                // Construction only needs the semantic frame it is closing.
                let frame = frames.pop().ok_or(DocumentBufferError::InvalidDocument)?;
                match frame {
                    ScopeFrame::Label => context.push(Instruction::EndLabel),
                    ScopeFrame::Group { start, outer } => {
                        let distance = offset(context.elements.len() - start)?;
                        let Instruction::StartGroup { request, id, .. } = context.elements[start]
                        else {
                            return Err(DocumentBufferError::InvalidDocument);
                        };
                        let inner = context.facts.end_group(request, outer);
                        let effect = inner.effect();
                        // The wire format omits flat widths. Completed children
                        // already have their summaries, or stop this scan.
                        context.elements[start] = if id.is_none()
                            && !effect.preferred_breaks()
                            && let Some(summary) =
                                super::flat_summary(&context.elements[start + 1..])
                        {
                            Instruction::StartGroupWithFlatWidth {
                                summary,
                                end_offset: distance,
                            }
                        } else {
                            Instruction::StartGroup {
                                request,
                                effect,
                                id,
                                end_offset: distance,
                            }
                        };
                        context.push(Instruction::EndGroup(inner));
                    }
                    ScopeFrame::RichIndent(kind) => {
                        context.push(Instruction::EndRichIndent(kind));
                    }
                    ScopeFrame::Indent | ScopeFrame::AbsoluteIndent => {
                        context.push(Instruction::EndIndent);
                    }
                    ScopeFrame::Align { width } => {
                        if width != 0 {
                            context.push(Instruction::EndAlign { width });
                        }
                    }
                    ScopeFrame::IndentIfBreak { start } => {
                        let distance = offset(context.elements.len() - start)?;
                        let Instruction::StartIndentIfBreak { end_offset, .. } =
                            &mut context.elements[start]
                        else {
                            return Err(DocumentBufferError::InvalidDocument);
                        };
                        *end_offset = distance;
                        context.push(Instruction::EndIndent);
                    }
                    ScopeFrame::IfBreak { broken, id, outer } => {
                        let fragment = context.finish();
                        context = outer;
                        let condition = Condition::Break(target(ids, id)?);
                        let (broken, flat) = if broken {
                            (fragment, empty)
                        } else {
                            (empty, fragment)
                        };
                        make_conditional(allocator, &mut context, condition, broken, flat)?;
                    }
                    ScopeFrame::Fill { outer } => {
                        context.fill = outer;
                        context.push(Instruction::EndFill);
                    }
                    ScopeFrame::FillPart { start, outer } => {
                        context.fill = outer;
                        let distance = offset(context.elements.len() - start)?;
                        let Instruction::StartFillPart { end_offset } =
                            &mut context.elements[start]
                        else {
                            return Err(DocumentBufferError::InvalidDocument);
                        };
                        *end_offset = distance;
                        context.push(Instruction::EndFillPart);
                    }
                    ScopeFrame::Suffix {
                        start,
                        outer_fill,
                        outer_requires_fill,
                    } => {
                        if context.requires_fill {
                            return Err(DocumentBufferError::InvalidDocument);
                        }
                        context.requires_fill = outer_requires_fill;
                        context.fill = outer_fill;
                        let distance = offset(context.elements.len() - start)?;
                        let Instruction::StartLineSuffix { end_offset } =
                            &mut context.elements[start]
                        else {
                            return Err(DocumentBufferError::InvalidDocument);
                        };
                        *end_offset = distance;
                        context.push(Instruction::EndLineSuffix);
                    }
                }
            }
            Op::Ref(id) => {
                let (fragment, requires_fill) = resolve(*id)?;
                context.append_fragment(fragment, requires_fill)?;
            }
            Op::IfIndentWidth(test, yes, no) => {
                let yes = resolve(*yes)?;
                let no = resolve(*no)?;
                make_conditional(
                    allocator,
                    &mut context,
                    Condition::IndentWidth(*test),
                    yes,
                    no,
                )?;
            }
            Op::IfBreak(id, broken, flat) => {
                let broken = resolve(*broken)?;
                let flat = resolve(*flat)?;
                let condition = Condition::Break(target(ids, *id)?);
                make_conditional(allocator, &mut context, condition, broken, flat)?;
            }
            Op::Choices(range) => {
                let (fallback, preferred_ids) = children(range)
                    .split_last()
                    .ok_or(DocumentBufferError::InvalidDocument)?;
                let mut preferred = ArenaVec::with_capacity_in(preferred_ids.len(), allocator);
                for id in preferred_ids {
                    let (fragment, requires_fill) = resolve(*id)?;
                    context.require_fill_body(requires_fill)?;
                    preferred.push(fragment);
                }
                let (fallback, requires_fill) = resolve(*fallback)?;
                context.require_fill_body(requires_fill)?;
                let group = if preferred.is_empty() {
                    // A sole state is both contents and fallback in Prettier.
                    super::group::with_states(
                        allocator,
                        GroupRequest::Auto,
                        None,
                        fallback,
                        allocator.alloc([fallback]),
                    )
                    .element()
                } else {
                    super::group::compact(allocator, preferred.into_bump_slice(), fallback)
                        .element()
                };
                context.push(group);
            }
            Op::Group {
                expanded,
                id,
                children: range,
            } => {
                let (contents, states) = children(range)
                    .split_first()
                    .ok_or(DocumentBufferError::InvalidDocument)?;
                let (contents, requires_fill) = resolve(*contents)?;
                let request = GroupRequest::from(*expanded);
                let id = group(ids, *id)?;
                context.require_fill_body(requires_fill)?;
                if !states.is_empty() {
                    let mut fragments = ArenaVec::with_capacity_in(states.len(), allocator);
                    for state in states {
                        let (fragment, requires_fill) = resolve(*state)?;
                        context.require_fill_body(requires_fill)?;
                        fragments.push(fragment);
                    }
                    let group = super::group::with_states(
                        allocator,
                        request,
                        id,
                        contents,
                        fragments.into_bump_slice(),
                    );
                    context.push(group.element());
                } else {
                    let effect = BreakEffect::from_request(request).join(contents.effect());
                    let outer = context.facts.begin_group();
                    context.push(Instruction::StartGroup {
                        request,
                        effect,
                        id,
                        end_offset: 2,
                    });
                    context.push(Instruction::fragment(contents));
                    let inner = context.facts.end_group(request, outer);
                    context.push(Instruction::EndGroup(inner));
                }
            }
            Op::Simple(15) => context.push(Instruction::LineSuffixBoundary),
            Op::Simple(27) => context.push(Instruction::Trim),
            Op::Simple(28) => context.push(Instruction::Cursor),
            Op::Simple(16) => {
                context.push(Instruction::BreakParent);
            }
            _ => return Err(DocumentBufferError::InvalidDocument),
        }
    }
    if !frames.is_empty() {
        return Err(DocumentBufferError::InvalidDocument);
    }
    Ok(context.finish())
}

pub(super) fn decode<'a>(allocator: &'a Allocator, bytes: &'a [u8]) -> Result<Doc<'a>> {
    if bytes.len() > u32::MAX as usize {
        return Err(DocumentBufferError::LimitExceeded);
    }
    let mut reader = Reader { bytes, at: 0 };
    if reader.take(4)? != b"SWCD" {
        return Err(DocumentBufferError::InvalidDocument);
    }
    let version = reader.word()?;
    if version != crate::DOCUMENT_FORMAT_VERSION {
        return Err(DocumentBufferError::UnsupportedVersion(version));
    }
    let count = reader.word()? as usize;
    let pool_len = reader.word()? as usize;
    if count == 0 || count > (bytes.len() - reader.at) / 4 {
        return Err(DocumentBufferError::InvalidDocument);
    }
    let mut parser = ParseState {
        fragment_count: count,
        scopes: Vec::new(),
        max_label: None,
        references: Vec::new(),
        ops: Vec::new(),
    };
    let mut fragments = fragment_table(count)?;
    for _ in 0..count {
        let len = reader.word()? as usize;
        fragments.push(parse_fragment(reader.take(len)?, &mut parser)?);
    }
    let pool = reader.take(pool_len)?;
    let label_data = &bytes[reader.at..];
    if let Some(count) = label_count(label_data)?
        && parser.max_label.is_some_and(|id| id >= count)
    {
        return Err(DocumentBufferError::InvalidDocument);
    }
    let order = order(&fragments, &parser.references)?;
    let mut built = fragment_table(count)?;
    built.resize(count, None);
    let strings = StringCache {
        texts: TextCache::new(parser.ops.len(), pool.len()),
        prefixes: HashMap::default(),
        indent_prefixes: HashMap::default(),
        budget: reader
            .at
            .checked_mul(8)
            .ok_or(DocumentBufferError::LimitExceeded)?,
    };
    let mut state = BuildState {
        ids: HashMap::default(),
        strings,
        frames: Vec::new(),
    };
    for id in order {
        built[id] = Some(build(
            allocator,
            &parser.ops[fragments[id].ops.clone()],
            &parser.references,
            pool,
            &built,
            &mut state,
        )?);
    }
    let (root, requires_fill) = built[0].ok_or(DocumentBufferError::InvalidDocument)?;
    if requires_fill {
        return Err(DocumentBufferError::InvalidDocument);
    }
    let group_count =
        u32::try_from(state.ids.len()).map_err(|_| DocumentBufferError::InvalidDocument)?;
    Ok(Doc {
        allocator,
        root,
        group_count,
        label_data,
    })
}
