//! Checked decoding of the versioned document transport.
use std::{collections::HashMap, fmt, num::NonZeroU32};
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
    Ref(usize),
    Choices(Vec<usize>),
    Group {
        expanded: bool,
        id: u32,
        contents: usize,
        states: Option<Vec<usize>>,
    },
    IfBreak(u32, usize, usize),
    IfIndentWidth(IndentRange, usize, usize),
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

fn reference(r: &mut Reader<'_>, count: usize) -> Result<usize> {
    let id = r.word()? as usize;
    if id >= count {
        return Err(DocumentBufferError::InvalidDocument);
    }
    Ok(id)
}

fn parse_fragment(bytes: &[u8], count: usize) -> Result<Vec<Op>> {
    let mut r = Reader { bytes, at: 0 };
    let mut ops = Vec::new();
    let mut stack = Vec::new();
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
                stack.push(tag);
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
                stack.push(tag);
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
                stack.push(tag);
                Op::Start(ScopeStart::IndentIfBreak {
                    id,
                    negate: flags != 0,
                })
            }
            6 | 19 | 30 | 33 | 35 => {
                let value = r.word()?;
                stack.push(tag);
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
            9 => Op::Ref(reference(&mut r, count)?),
            10 => {
                let n = r.word()? as usize;
                if n == 0 || n > (bytes.len() - r.at) / 4 {
                    return Err(DocumentBufferError::InvalidDocument);
                }
                let mut ids = Vec::with_capacity(n);
                for _ in 0..n {
                    ids.push(reference(&mut r, count)?);
                }
                Op::Choices(ids)
            }
            22 => {
                let flags = r.byte()?;
                if flags & !3 != 0 {
                    return Err(DocumentBufferError::InvalidDocument);
                }
                let id = r.word()?;
                let contents = reference(&mut r, count)?;
                let states = if flags & 2 != 0 {
                    let n = r.word()? as usize;
                    if n == 0 || n > (bytes.len() - r.at) / 4 {
                        return Err(DocumentBufferError::InvalidDocument);
                    }
                    let mut states = Vec::with_capacity(n);
                    for _ in 0..n {
                        states.push(reference(&mut r, count)?);
                    }
                    Some(states)
                } else {
                    None
                };
                Op::Group {
                    expanded: flags & 1 != 0,
                    id,
                    contents,
                    states,
                }
            }
            23 | 32 => {
                let start = r.word()?;
                let len = r.word()?;
                stack.push(tag);
                Op::Start(if tag == 23 {
                    ScopeStart::AlignText(start, len)
                } else {
                    ScopeStart::AbsoluteIndentPrefix(start, len)
                })
            }
            24..=26 => {
                stack.push(tag);
                Op::Start(ScopeStart::RichIndent(
                    wire::rich_indent_kind(tag).ok_or(DocumentBufferError::InvalidDocument)?,
                ))
            }
            34 => Op::IndentPadding(r.word()?),
            15 | 16 | 27 | 28 => Op::Simple(tag),
            29 => {
                stack.push(tag);
                Op::Start(ScopeStart::Label(LabelId(r.word()?)))
            }
            17 => {
                let end = r.byte()?;
                let start = stack.pop().ok_or(DocumentBufferError::InvalidDocument)?;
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
                    reference(&mut r, count)?,
                    reference(&mut r, count)?,
                )
            }
            21 => Op::IfBreak(
                r.word()?,
                reference(&mut r, count)?,
                reference(&mut r, count)?,
            ),
            _ => return Err(DocumentBufferError::InvalidDocument),
        };
        ops.push(op);
    }
    if !stack.is_empty() {
        return Err(DocumentBufferError::InvalidDocument);
    }
    Ok(ops)
}

fn order(fragments: &[Vec<Op>]) -> Result<Vec<usize>> {
    let mut edges = Vec::with_capacity(fragments.len());
    for fragment in fragments {
        let mut children = Vec::new();
        for op in fragment {
            match op {
                Op::Ref(id) => children.push(*id),
                Op::Choices(ids) => children.extend_from_slice(ids),
                Op::IfBreak(_, first, second) | Op::IfIndentWidth(_, first, second) => {
                    children.extend([*first, *second])
                }
                Op::Group {
                    contents, states, ..
                } => {
                    children.push(*contents);
                    if let Some(states) = states {
                        children.extend_from_slice(states);
                    }
                }
                _ => {}
            }
        }
        edges.push(children);
    }
    let mut state = vec![0u8; fragments.len()];
    let mut result = Vec::with_capacity(fragments.len());
    for id in 0..fragments.len() {
        if state[id] != 0 {
            continue;
        }
        let mut stack = vec![(id, 0)];
        state[id] = 1;
        while let Some((id, next)) = stack.last_mut() {
            if *next == edges[*id].len() {
                state[*id] = 2;
                result.push(*id);
                stack.pop();
                continue;
            }
            let child = edges[*id][*next];
            *next += 1;
            match state[child] {
                0 => {
                    state[child] = 1;
                    stack.push((child, 0));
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
    fn new(allocator: &'a Allocator) -> Self {
        Self {
            elements: ArenaVec::new_in(allocator),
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

struct StringCache<'a> {
    texts: HashMap<(u32, u32), Text<'a>>,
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

fn build<'a>(
    allocator: &'a Allocator,
    ops: &[Op],
    pool: &'a [u8],
    built: &[Option<(Fragment<'a>, bool)>],
    ids: &mut HashMap<u32, GroupId>,
    strings: &mut StringCache<'a>,
) -> Result<(Fragment<'a>, bool)> {
    // A reference-only fragment shares its target, including any enclosing fill requirement.
    if let [Op::Ref(id)] = ops {
        return built[*id].ok_or(DocumentBufferError::InvalidDocument);
    }
    let StringCache {
        texts,
        prefixes,
        indent_prefixes,
        budget: text_budget,
    } = strings;
    let mut context = Context::new(allocator);
    let mut frames: Vec<ScopeFrame<'a>> = Vec::new();
    let empty = Context::new(allocator).finish();
    for op in ops {
        match op {
            Op::Text(start, len) => {
                let key = (*start, *len);
                let text = if let Some(text) = texts.get(&key) {
                    *text
                } else {
                    let source = pool_string(pool, text_budget, *start, *len)?;
                    let text = Text::new(source);
                    texts.insert(key, text);
                    text
                };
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
                        let outer = std::mem::replace(&mut context, Context::new(allocator));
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
                let (fragment, requires_fill) =
                    built[*id].ok_or(DocumentBufferError::InvalidDocument)?;
                context.append_fragment(fragment, requires_fill)?;
            }
            Op::IfIndentWidth(test, yes, no) => {
                let yes = built[*yes].ok_or(DocumentBufferError::InvalidDocument)?;
                let no = built[*no].ok_or(DocumentBufferError::InvalidDocument)?;
                make_conditional(
                    allocator,
                    &mut context,
                    Condition::IndentWidth(*test),
                    yes,
                    no,
                )?;
            }
            Op::IfBreak(id, broken, flat) => {
                let broken = built[*broken].ok_or(DocumentBufferError::InvalidDocument)?;
                let flat = built[*flat].ok_or(DocumentBufferError::InvalidDocument)?;
                let condition = Condition::Break(target(ids, *id)?);
                make_conditional(allocator, &mut context, condition, broken, flat)?;
            }
            Op::Choices(ids) => {
                let mut preferred = ArenaVec::new_in(allocator);
                for id in &ids[..ids.len() - 1] {
                    let (fragment, requires_fill) =
                        built[*id].ok_or(DocumentBufferError::InvalidDocument)?;
                    context.require_fill_body(requires_fill)?;
                    preferred.push(fragment);
                }
                let (fallback, requires_fill) = built
                    [*ids.last().ok_or(DocumentBufferError::InvalidDocument)?]
                .ok_or(DocumentBufferError::InvalidDocument)?;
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
                contents,
                states,
            } => {
                let (contents, requires_fill) =
                    built[*contents].ok_or(DocumentBufferError::InvalidDocument)?;
                let request = GroupRequest::from(*expanded);
                let id = group(ids, *id)?;
                context.require_fill_body(requires_fill)?;
                if let Some(states) = states {
                    let mut fragments = ArenaVec::with_capacity_in(states.len(), allocator);
                    for state in states {
                        let (fragment, requires_fill) =
                            built[*state].ok_or(DocumentBufferError::InvalidDocument)?;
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
    let mut fragments = Vec::with_capacity(count);
    for _ in 0..count {
        let len = reader.word()? as usize;
        fragments.push(parse_fragment(reader.take(len)?, count)?);
    }
    let pool = reader.take(pool_len)?;
    let label_data = &bytes[reader.at..];
    if let Some(count) = label_count(label_data)?
        && fragments
            .iter()
            .flatten()
            .any(|op| matches!(op, Op::Start(ScopeStart::Label(LabelId(id))) if *id >= count))
    {
        return Err(DocumentBufferError::InvalidDocument);
    }
    let order = order(&fragments)?;
    let mut built = vec![None; count];
    let mut ids = HashMap::default();
    let mut strings = StringCache {
        texts: HashMap::default(),
        prefixes: HashMap::default(),
        indent_prefixes: HashMap::default(),
        budget: reader
            .at
            .checked_mul(8)
            .ok_or(DocumentBufferError::LimitExceeded)?,
    };
    for id in order {
        built[id] = Some(build(
            allocator,
            &fragments[id],
            pool,
            &built,
            &mut ids,
            &mut strings,
        )?);
    }
    let (root, requires_fill) = built[0].ok_or(DocumentBufferError::InvalidDocument)?;
    if requires_fill {
        return Err(DocumentBufferError::InvalidDocument);
    }
    let group_count = u32::try_from(ids.len()).map_err(|_| DocumentBufferError::InvalidDocument)?;
    Ok(Doc {
        allocator,
        root,
        group_count,
        label_data,
    })
}
