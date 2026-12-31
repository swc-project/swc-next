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
    text::{Text, Width},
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
    End,
    Ref,
    Choices(u32),
    Group {
        expanded: bool,
        id: u32,
        state_count: u32,
    },
    IfBreak(u32),
    IfMeasuredBreak(Range<u32>),
    IfIndentWidth(IndentRange),
    LineSuffixBoundary,
    Trim,
    Cursor,
    BreakParent,
    StartGroup {
        expanded: bool,
        id: u32,
    },
    StartIndent,
    StartAlign(u32),
    StartIndentIfBreak {
        id: u32,
        negate: bool,
    },
    StartIfBreak {
        broken: bool,
        id: u32,
    },
    StartFill,
    StartFillPart,
    StartSuffix,
    StartAbsoluteIndent(u32),
    StartAbsoluteIndentPrefix(u32, u32),
    StartIndentPart(IndentPart),
    StartAlignText(u32, u32),
    StartRichIndent(RichIndentKind),
    StartLabel(LabelId),
}

// Keeping scope starts in Op leaves room for two operands and flags
// without adding a second discriminant to every operation.
const _: () = assert!(std::mem::size_of::<Op>() <= 12);

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn byte(&mut self) -> Result<u8> {
        self.bytes
            .split_off_first()
            .copied()
            .ok_or(DocumentBufferError::InvalidDocument)
    }

    fn word(&mut self) -> Result<u32> {
        let (word, rest) = self
            .bytes
            .split_first_chunk::<4>()
            .ok_or(DocumentBufferError::InvalidDocument)?;
        self.bytes = rest;
        Ok(u32::from_le_bytes(*word))
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        self.bytes
            .split_off(..len)
            .ok_or(DocumentBufferError::InvalidDocument)
    }
}

fn label_count(data: &[u8]) -> Result<Option<u32>> {
    if data.is_empty() {
        return Ok(None);
    }
    let mut reader = Reader { bytes: data };
    if reader.word()? as usize != reader.bytes.len() {
        return Err(DocumentBufferError::InvalidDocument);
    }
    let count = reader.word()?;
    if count == 0 || count as usize > reader.bytes.len() / 4 {
        return Err(DocumentBufferError::InvalidDocument);
    }
    for _ in 0..count {
        let len = reader.word()? as usize;
        reader.take(len)?;
    }
    if !reader.bytes.is_empty() {
        return Err(DocumentBufferError::InvalidDocument);
    }
    Ok(Some(count))
}

struct ParseState {
    fragment_count: usize,
    scopes: Vec<u8>,
    max_label: Option<u32>,
    // Both dependency traversal and construction consume these edges in
    // wire order within each fragment. Ops only need variable list lengths.
    references: Vec<u32>,
    measured: Vec<u32>,
    ops: Vec<Op>,
}

impl ParseState {
    fn reference(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let id = r.word()?;
        if id as usize >= self.fragment_count {
            return Err(DocumentBufferError::InvalidDocument);
        }
        self.references.push(id);
        Ok(())
    }

    fn reference_list(&mut self, r: &mut Reader<'_>) -> Result<u32> {
        let n = r.word()?;
        if n == 0 || n as usize > r.bytes.len() / 4 {
            return Err(DocumentBufferError::InvalidDocument);
        }
        for _ in 0..n {
            self.reference(r)?;
        }
        Ok(n)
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
    let mut r = Reader { bytes };
    let ops_start = state.ops.len();
    let children_start = state.references.len();
    debug_assert!(state.scopes.is_empty());
    // The bounds-checked fragment excludes the pool and labels. Estimate
    // one op per eight bytes and preserve Vec's power-of-two growth.
    // Cap the hint at 4096 ops even if the first tag is invalid.
    if ops_start == 0 {
        let hint = bytes.len().min(32 * 1024).next_power_of_two() / 8;
        state.ops.reserve(hint);
    }
    while let Some(&tag) = r.bytes.split_off_first() {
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
                if tag == 3 {
                    Op::StartGroup {
                        expanded: flag != 0,
                        id,
                    }
                } else {
                    Op::StartIfBreak {
                        broken: flag != 0,
                        id,
                    }
                }
            }
            4 | 11 | 12 | 14 => {
                state.scopes.push(tag);
                match tag {
                    4 => Op::StartIndent,
                    11 => Op::StartFill,
                    12 => Op::StartFillPart,
                    14 => Op::StartSuffix,
                    _ => unreachable!(),
                }
            }
            7 => {
                let flags = r.byte()?;
                if flags & !1 != 0 {
                    return Err(DocumentBufferError::InvalidDocument);
                }
                let id = r.word()?;
                state.scopes.push(tag);
                Op::StartIndentIfBreak {
                    id,
                    negate: flags != 0,
                }
            }
            6 | 19 | 30 | 33 | 35 => {
                let value = r.word()?;
                state.scopes.push(tag);
                match tag {
                    6 => Op::StartAlign(value),
                    19 => Op::StartAbsoluteIndent(value),
                    33 => Op::StartIndentPart(IndentPart::Remainder(value)),
                    35 => Op::StartIndentPart(IndentPart::Prefix(value)),
                    30 if value > wire::MAX_SPACE_INDENT => {
                        return Err(DocumentBufferError::LimitExceeded);
                    }
                    30 => Op::StartRichIndent(RichIndentKind::SpaceIndent(NonZeroU32::new(value))),
                    _ => unreachable!(),
                }
            }
            9 => {
                state.reference(&mut r)?;
                Op::Ref
            }
            10 => Op::Choices(state.reference_list(&mut r)?),
            22 => {
                let flags = r.byte()?;
                if flags & !3 != 0 {
                    return Err(DocumentBufferError::InvalidDocument);
                }
                let id = r.word()?;
                state.reference(&mut r)?;
                let state_count = if flags & 2 != 0 {
                    state.reference_list(&mut r)?
                } else {
                    0
                };
                Op::Group {
                    expanded: flags & 1 != 0,
                    id,
                    state_count,
                }
            }
            23 | 32 => {
                let start = r.word()?;
                let len = r.word()?;
                state.scopes.push(tag);
                if tag == 23 {
                    Op::StartAlignText(start, len)
                } else {
                    Op::StartAbsoluteIndentPrefix(start, len)
                }
            }
            24..=26 => {
                state.scopes.push(tag);
                Op::StartRichIndent(
                    wire::rich_indent_kind(tag).ok_or(DocumentBufferError::InvalidDocument)?,
                )
            }
            34 => Op::IndentPadding(r.word()?),
            15 => Op::LineSuffixBoundary,
            16 => Op::BreakParent,
            27 => Op::Trim,
            28 => Op::Cursor,
            29 => {
                state.scopes.push(tag);
                let id = r.word()?;
                state.max_label = state.max_label.max(Some(id));
                Op::StartLabel(LabelId(id))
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
                state.reference(&mut r)?;
                state.reference(&mut r)?;
                Op::IfIndentWidth(IndentRange { min, max })
            }
            21 => {
                let id = r.word()?;
                state.reference(&mut r)?;
                state.reference(&mut r)?;
                Op::IfBreak(id)
            }
            36 => {
                let count = r.word()? as usize;
                if count == 0 || count > r.bytes.len() / 4 {
                    return Err(DocumentBufferError::InvalidDocument);
                }
                let start = offset(state.measured.len())?;
                for _ in 0..count {
                    state.measured.push(r.word()?);
                }
                state.reference(&mut r)?;
                state.reference(&mut r)?;
                Op::IfMeasuredBreak(start..offset(state.measured.len())?)
            }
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
    test: Condition<'a>,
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

// Keep the same compact source and width as the emitted instruction.
type CachedText<'a> = (ThinStr<'a>, Width);

struct TextCache<'a> {
    slots: Vec<Option<(u64, CachedText<'a>)>>,
    overflow: HashMap<u64, CachedText<'a>>,
}

impl<'a> TextCache<'a> {
    fn new(ops: usize, pool_len: usize) -> Self {
        // Allow a direct slot per two operations, bounded by the pool and
        // a fixed limit for repetitive or untrusted documents.
        let capacity = ops.div_ceil(2).min(pool_len).min(8_192).next_power_of_two();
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
    ) -> Result<CachedText<'a>> {
        let key = (u64::from(start) << 32) | u64::from(len);
        let mask = self.slots.len() - 1;
        let index = rustc_hash::FxBuildHasher.hash_one(key) as usize & mask;
        let slot = &mut self.slots[index];
        // Keep the first range in each slot. Collisions stay in the map so
        // every distinct range is charged against the budget exactly once.
        let mut decode =
            || pool_string(pool, budget, start, len).map(|source| Text::new(source).into_parts());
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
    measured: Vec<u32>,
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
    let mut children = references.iter();
    let mut next_child = || {
        let id = *children
            .next()
            .ok_or(DocumentBufferError::InvalidDocument)?;
        built[id as usize].ok_or(DocumentBufferError::InvalidDocument)
    };
    // A reference-only fragment shares its target, including any enclosing fill requirement.
    if let [Op::Ref] = ops {
        return next_child();
    }
    let BuildState {
        measured,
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
        let start = context.elements.len();
        match *op {
            Op::Text(start, len) => {
                let (source, width) = texts.get(pool, text_budget, start, len)?;
                context.push(Instruction::Text { source, width });
            }
            Op::IndentPadding(used) => context.push(Instruction::IndentPadding(used)),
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
            Op::StartLabel(id) => {
                context.push(Instruction::StartLabel(id));
                frames.push(ScopeFrame::Label);
            }
            Op::StartGroup { expanded, id } => {
                let outer = context.facts.begin_group();
                context.push(Instruction::StartGroup {
                    request: GroupRequest::from(expanded),
                    effect: BreakEffect::default(),
                    id: group(ids, id)?,
                    end_offset: 0,
                });
                frames.push(ScopeFrame::Group { start, outer });
            }
            Op::StartIndent => {
                context.push(Instruction::StartIndent);
                frames.push(ScopeFrame::Indent);
            }
            Op::StartAlign(width) => {
                if width != 0 {
                    context.push(Instruction::StartAlign { width });
                }
                frames.push(ScopeFrame::Align { width });
            }
            Op::StartIndentIfBreak { id, negate } => {
                context.push(Instruction::StartIndentIfBreak {
                    target: target(ids, id)?,
                    negate,
                    end_offset: 0,
                });
                frames.push(ScopeFrame::IndentIfBreak { start });
            }
            Op::StartIfBreak { broken, id } => {
                let outer = std::mem::replace(&mut context, Context::new(allocator, 0));
                frames.push(ScopeFrame::IfBreak { broken, id, outer });
            }
            Op::StartFill => {
                let outer = std::mem::replace(&mut context.fill, FillPosition::Body);
                context.push(Instruction::StartFill);
                frames.push(ScopeFrame::Fill { outer });
            }
            Op::StartFillPart => {
                context.require_fill_body(true)?;
                let outer = std::mem::replace(&mut context.fill, FillPosition::Part);
                context.push(Instruction::StartFillPart { end_offset: 0 });
                frames.push(ScopeFrame::FillPart { start, outer });
            }
            Op::StartSuffix => {
                let outer_fill = std::mem::replace(&mut context.fill, FillPosition::Outside);
                let outer_requires_fill = context.requires_fill;
                context.requires_fill = false;
                context.push(Instruction::StartLineSuffix { end_offset: 0 });
                frames.push(ScopeFrame::Suffix {
                    start,
                    outer_fill,
                    outer_requires_fill,
                });
            }
            Op::StartAlignText(start, len) => {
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
                frames.push(ScopeFrame::RichIndent(RichIndentKind::AlignText));
            }
            Op::StartRichIndent(kind) => {
                context.push(match kind {
                    RichIndentKind::Dedent => Instruction::StartDedent,
                    RichIndentKind::MarkRoot => Instruction::StartMarkRoot,
                    RichIndentKind::DedentToRoot => Instruction::StartDedentToRoot,
                    RichIndentKind::SpaceIndent(width) => Instruction::StartSpaceIndent(width),
                    RichIndentKind::AlignText => {
                        return Err(DocumentBufferError::InvalidDocument);
                    }
                });
                frames.push(ScopeFrame::RichIndent(kind));
            }
            Op::StartAbsoluteIndentPrefix(start, len) => {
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
                frames.push(ScopeFrame::Indent);
            }
            Op::StartIndentPart(part) => {
                context.push(Instruction::StartIndentPart(part));
                frames.push(ScopeFrame::Indent);
            }
            Op::StartAbsoluteIndent(width) => {
                context.push(Instruction::StartAbsoluteIndent { width });
                frames.push(ScopeFrame::Indent);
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
                        let inner = context.facts.end_group(request, id, outer);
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
                    ScopeFrame::Indent => {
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
            Op::Ref => {
                let (fragment, requires_fill) = next_child()?;
                context.append_fragment(fragment, requires_fill)?;
            }
            Op::IfIndentWidth(test) => {
                let yes = next_child()?;
                let no = next_child()?;
                make_conditional(
                    allocator,
                    &mut context,
                    Condition::IndentWidth(test),
                    yes,
                    no,
                )?;
            }
            Op::IfMeasuredBreak(ref range) => {
                let source = &measured[range.start as usize..range.end as usize];
                let mut groups = ArenaVec::with_capacity_in(source.len(), allocator);
                for &id in source {
                    groups.push(group(ids, id)?.ok_or(DocumentBufferError::InvalidDocument)?);
                }
                make_conditional(
                    allocator,
                    &mut context,
                    Condition::MeasuredBreak(super::thin::ThinSlice::new(groups.into_bump_slice())),
                    next_child()?,
                    next_child()?,
                )?;
            }
            Op::IfBreak(id) => {
                let broken = next_child()?;
                let flat = next_child()?;
                let condition = Condition::Break(target(ids, id)?);
                make_conditional(allocator, &mut context, condition, broken, flat)?;
            }
            Op::Choices(count) => {
                let mut preferred = ArenaVec::with_capacity_in(count as usize - 1, allocator);
                for _ in 1..count {
                    let (fragment, requires_fill) = next_child()?;
                    context.require_fill_body(requires_fill)?;
                    preferred.push(fragment);
                }
                let (fallback, requires_fill) = next_child()?;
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
                state_count,
            } => {
                let (contents, requires_fill) = next_child()?;
                let request = GroupRequest::from(expanded);
                let id = group(ids, id)?;
                context.require_fill_body(requires_fill)?;
                if state_count != 0 {
                    let mut fragments = ArenaVec::with_capacity_in(state_count as usize, allocator);
                    for _ in 0..state_count {
                        let (fragment, requires_fill) = next_child()?;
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
                    let inner = context.facts.end_group(request, id, outer);
                    context.push(Instruction::EndGroup(inner));
                }
            }
            Op::LineSuffixBoundary => context.push(Instruction::LineSuffixBoundary),
            Op::Trim => context.push(Instruction::Trim),
            Op::Cursor => context.push(Instruction::Cursor),
            Op::BreakParent => context.push(Instruction::BreakParent),
        }
    }
    if !frames.is_empty() || !children.as_slice().is_empty() {
        return Err(DocumentBufferError::InvalidDocument);
    }
    Ok(context.finish())
}

pub(super) fn decode<'a>(allocator: &'a Allocator, bytes: &'a [u8]) -> Result<Doc<'a>> {
    if bytes.len() > u32::MAX as usize {
        return Err(DocumentBufferError::LimitExceeded);
    }
    let mut reader = Reader { bytes };
    if reader.take(4)? != b"SWCD" {
        return Err(DocumentBufferError::InvalidDocument);
    }
    let version = reader.word()?;
    if version != crate::DOCUMENT_FORMAT_VERSION {
        return Err(DocumentBufferError::UnsupportedVersion(version));
    }
    let count = reader.word()? as usize;
    let pool_len = reader.word()? as usize;
    if count == 0 || count > reader.bytes.len() / 4 {
        return Err(DocumentBufferError::InvalidDocument);
    }
    let mut parser = ParseState {
        fragment_count: count,
        scopes: Vec::new(),
        max_label: None,
        references: Vec::new(),
        measured: Vec::new(),
        ops: Vec::new(),
    };
    let mut fragments = fragment_table(count)?;
    for _ in 0..count {
        let len = reader.word()? as usize;
        fragments.push(parse_fragment(reader.take(len)?, &mut parser)?);
    }
    let pool = reader.take(pool_len)?;
    let label_data = reader.bytes;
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
        budget: (bytes.len() - label_data.len())
            .checked_mul(8)
            .ok_or(DocumentBufferError::LimitExceeded)?,
    };
    let mut state = BuildState {
        measured: parser.measured,
        ids: HashMap::default(),
        strings,
        frames: Vec::new(),
    };
    for id in order {
        built[id] = Some(build(
            allocator,
            &parser.ops[fragments[id].ops.clone()],
            &parser.references[fragments[id].children.clone()],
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
