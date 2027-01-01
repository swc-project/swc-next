mod container;
mod delimited;
mod html;
mod table;

use std::{borrow::Cow, sync::Arc};

use self::container::{ContainerCursor, ContainerInput, ProjectedDelimiters};
use self::delimited::{DelimitedBlocks, math_open};
pub use self::delimited::{liquid_block_delimiter, starts_block_math};
use self::html::{HtmlEnd, complete_html_tag, html_mode};
pub use self::html::{
    html_interrupts_after_reflow, html_interrupts_paragraph, is_standalone_html_tag,
};
pub use self::table::is_table_delimiter_row;
pub(crate) use self::table::table_pipes;
use crate::{
    Block, BlockEvent, CodeSource, Definition, DefinitionEntry, DefinitionIndex, Dialect, Fence,
    FrontMatter, FrontMatterStyle, Heading, Ignore, ParseOptions, RecoveryReason, SourceLine,
    SourceLines, Span, Syntax, Task, inline, link, source::span_bytes,
};

pub(crate) struct Parser<'a> {
    source: &'a str,
    options: &'a ParseOptions,
    /// Reused to collect one container's projected rows before building its children.
    projected_lines: Vec<SourceLine>,
    /// Preorder block records. Containers reserve their position before parsing
    /// children, then fill in the final extent and number of direct children.
    pub records: Vec<Block>,
    pub chunks: Vec<Vec<Block>>,
    pub definitions: Vec<DefinitionEntry>,
    pub definition_index: DefinitionIndex<'a>,
}

// Release consumed records while the sink builds its output. Split only between
// top-level blocks so that all open container slots remain in the current buffer.
const CHUNK_SIZE: usize = 512;
// Leave room for a container's children before the next split point.
const SPLIT_AT: usize = CHUNK_SIZE - CHUNK_SIZE / 8;

// Resolve imports only at the document margin, where all preceding blocks
// (including container records) are complete.
#[cfg(feature = "mdx")]
#[derive(Clone, Copy)]
pub(super) struct PreviousModules<'a>(&'a Parser<'a>);

#[cfg(feature = "mdx")]
impl<'a> PreviousModules<'a> {
    pub(super) fn since(self, start: u32) -> impl Iterator<Item = &'a str> {
        let parser = self.0;
        parser
            .chunks
            .iter()
            .chain([&parser.records])
            .flatten()
            .rev()
            .take_while(move |block| {
                block
                    .lines
                    .first()
                    .is_none_or(|line| line.content.start >= start)
            })
            .filter(|block| matches!(block.kind, BlockEvent::MdxEsm))
            .map(move |block| crate::span_text(parser.source, crate::extent(&block.lines)))
    }
}

// Lookahead belongs to one container, including its projected logical lines.
#[derive(Default)]
struct BlockLookahead {
    delimited: DelimitedBlocks,
    /// A delimiter can promote the last line of a longer paragraph to a header.
    table: Option<table::Header>,
    #[cfg(feature = "mdx")]
    projected: Option<crate::mdx::Projection>,
    #[cfg(feature = "mdx")]
    jsx: crate::mdx::JsxFlow,
}

enum BlockScope<'a> {
    Document,
    Nested,
    ListItem {
        end: usize,
        task: &'a mut Option<Task>,
    },
    Footnote {
        end: usize,
    },
}

impl<'a> Parser<'a> {
    pub fn new(source: &'a str, options: &'a ParseOptions) -> Self {
        Self {
            source,
            options,
            projected_lines: Vec::new(),
            records: Vec::new(),
            chunks: Vec::new(),
            definitions: Vec::new(),
            definition_index: DefinitionIndex::default(),
        }
    }

    pub fn blocks(&mut self, lines: SourceLines) -> usize {
        if self
            .options
            .limits
            .max_input_bytes
            .is_some_and(|limit| self.source.len() > limit)
        {
            self.records.push(Block {
                lines,
                kind: BlockEvent::Recovery(RecoveryReason::InputSize),
            });
            return 1;
        }
        self.records.reserve_exact(lines.len().min(CHUNK_SIZE));
        self.blocks_in(lines, 0, BlockScope::Document, None).1
    }

    fn reserve_container(&mut self) -> usize {
        let slot = self.records.len();
        self.records.push(Block {
            lines: SourceLines::default(),
            kind: BlockEvent::Blank,
        });
        slot
    }

    fn blocks_in(
        &mut self,
        lines: SourceLines,
        depth: usize,
        scope: BlockScope<'_>,
        containers: Option<ContainerCursor<'_>>,
    ) -> (usize, usize) {
        #[cfg(feature = "mdx")]
        if self.options.syntax.dialect == Dialect::Mdx {
            return self.blocks_for::<true>(lines, depth, scope, containers);
        }
        self.blocks_for::<false>(lines, depth, scope, containers)
    }

    // Keep the default block and paragraph loops free of MDX probes.
    fn blocks_for<const MDX: bool>(
        &mut self,
        lines: SourceLines,
        depth: usize,
        scope: BlockScope<'_>,
        mut containers: Option<ContainerCursor<'_>>,
    ) -> (usize, usize) {
        let source = self.source;
        let dialect = self.options.syntax.dialect;
        let root = matches!(scope, BlockScope::Document);
        let (end, mut first_task) = match scope {
            BlockScope::ListItem { end, task } => (end, Some(task)),
            BlockScope::Footnote { end } => (end, None),
            BlockScope::Document | BlockScope::Nested => (lines.len(), None),
        };
        #[cfg(feature = "mdx")]
        let mut imports = None;
        let mut lookahead = BlockLookahead::default();
        #[cfg(feature = "mdx")]
        if MDX && !root {
            lookahead.projected = crate::mdx::Projection::new(source, &lines[..end]);
        }
        let mut count = 0;
        let mut projected_delimiters = ProjectedDelimiters::default();
        let mut last_description = None;
        let mut p = 0;
        let mut definition_paragraph = false;
        while p < end {
            let slot = self.records.len();
            let rest = &lines[p..end];
            let line = lines[p];
            let first = line.first_content_byte(source);
            #[cfg_attr(not(feature = "mdx"), allow(unused_mut))]
            let mut opening = || {
                if root
                    && p == 0
                    && let Some(front) =
                        frontmatter(source, rest, self.options.syntax.extensions.front_matter)
                {
                    return Some(front);
                }
                #[cfg(feature = "mdx")]
                if MDX && matches!(first, Some(b'<' | b'{' | b'i' | b'e')) {
                    let (text, rows) = lookahead
                        .projected
                        .as_ref()
                        .map_or((source, rest), |view| view.from(p));
                    return crate::mdx::block(
                        text,
                        rows,
                        root.then_some((PreviousModules(self), &mut imports)),
                        &mut lookahead.jsx,
                    );
                }
                None
            };
            let (n, kind) = if depth >= self.options.limits.max_nesting {
                (rest.len(), BlockEvent::Recovery(RecoveryReason::Nesting))
            } else if let Some(header) = lookahead.table.take() {
                self.table(rest, p, header, &mut lookahead.delimited)
            } else if definition_paragraph
                && continues_paragraph(source, line, &self.options.syntax)
            {
                // Leading definitions are removed from the open paragraph. Its
                // remaining lines still follow paragraph continuation rules.
                self.definition(rest)
                    .unwrap_or_else(|| self.paragraph::<MDX>(rest, p, &mut lookahead))
            } else if first.is_none() {
                (
                    1 + rest[1..].iter().take_while(|l| l.blank(source)).count(),
                    BlockEvent::Blank,
                )
            } else if let Some(block) = opening() {
                block
            } else if !MDX && line.indent(source) >= 4 {
                self.indented(rest)
            } else if matches!(first, Some(b'\x60' | b'~'))
                && let Some(mark) = fence_open(source, line, dialect)
            {
                self.fence(&lines, p, mark)
            } else if first == Some(b'#')
                && let Some(head) = atx(source, line, dialect)
            {
                (1, BlockEvent::Heading(head))
            } else if matches!(first, Some(b'*' | b'_' | b'-')) && thematic(source, line, dialect) {
                (1, BlockEvent::ThematicBreak)
            } else if first == Some(b'>')
                && let Some(inner) = quote(source, line, dialect)
            {
                self.quote(
                    ContainerInput::new(rest, p, &mut projected_delimiters),
                    depth,
                    inner,
                    containers.as_mut().map(|scan| scan.at(p)),
                )
            } else if matches!(first, Some(b'*' | b'+' | b'-' | b'0'..=b'9'))
                && let Some(marker) = list_marker(source, line, dialect)
            {
                self.list(
                    ContainerInput::new(&lines[p..], p, &mut projected_delimiters),
                    depth,
                    marker,
                    containers.as_mut().map(|scan| scan.at(p)),
                )
            } else if first == Some(b'[')
                && self.options.syntax.extensions.footnotes
                && let Some(special) = self.footnote_definition(
                    ContainerInput::new(&lines[p..], p, &mut projected_delimiters),
                    depth,
                    containers.as_mut().map(|scan| scan.at(p)),
                )
            {
                special
            } else if matches!(first, Some(b'{' | b'$'))
                && let Some(block) = lookahead
                    .delimited
                    .at(source, rest, p, &self.options.syntax)
                    .and_then(|block| block.finish(source, rest, p))
            {
                block
            } else if first == Some(b'[')
                && let Some(definition) = self.definition(rest)
            {
                definition
            } else if first == Some(b'<')
                && let Some(special) = html_block(source, rest, dialect)
            {
                special
            } else if self.options.syntax.extensions.description_lists
                && p < *last_description.get_or_insert_with(|| {
                    p + rest
                        .iter()
                        .rposition(|line| line.has_description_marker(source))
                        .unwrap_or(0)
                })
                && let Some(list) = self.description_list(rest, depth)
            {
                list
            } else {
                self.paragraph::<MDX>(rest, p, &mut lookahead)
            };
            definition_paragraph = matches!(kind, BlockEvent::Definition(_));
            count += 1;
            if p == 0 && n == lines.len() {
                self.finish_block(slot, lines, kind, first_task);
                return (n, count);
            }
            let block_lines = if n == 1 {
                line.into()
            } else {
                lines.slice(p..p + n)
            };
            // A marker-only list opening leaves a blank source row before the
            // first content block, which determines whether the item is a task.
            let task = if matches!(kind, BlockEvent::Blank) {
                None
            } else {
                first_task.take()
            };
            self.finish_block(slot, block_lines, kind, task);
            p += n;
            if root && self.records.len() >= SPLIT_AT && p < end {
                let next = Vec::with_capacity((end - p).min(CHUNK_SIZE));
                self.chunks.push(std::mem::replace(&mut self.records, next));
            }
        }
        (p, count)
    }

    #[inline(always)]
    fn finish_block(
        &mut self,
        slot: usize,
        mut lines: SourceLines,
        kind: BlockEvent,
        first_task: Option<&mut Option<Task>>,
    ) {
        if let Some(task) = first_task
            && self.options.syntax.extensions.task_lists
            && matches!(kind, BlockEvent::Paragraph)
        {
            *task = container::strip_task(self.source, &mut lines);
        }
        let block = Block { lines, kind };
        if self.records.len() == slot {
            self.records.push(block);
        } else {
            self.records[slot] = block;
        }
    }

    fn definition(&mut self, lines: &[SourceLine]) -> Option<(usize, BlockEvent)> {
        let (n, definition) = parse_definition(self.source, lines, &self.options.syntax)?;
        let definition = Arc::new(definition);
        self.definition_index
            .links
            .0
            .entry(crate::DefinitionKey(definition.clone()))
            .or_insert(self.definitions.len());
        self.definitions.push(DefinitionEntry {
            span: extent(&lines[..n]),
            definition: definition.clone(),
        });
        Some((n, BlockEvent::Definition(definition)))
    }

    fn fence(&self, lines: &SourceLines, start: usize, mark: FenceMark) -> (usize, BlockEvent) {
        let source = self.source;
        let body_start = start + 1;
        let close = lines[body_start..]
            .iter()
            .enumerate()
            .find_map(|(i, &line)| {
                fence_close(source, line, mark, self.options.syntax.dialect)
                    .map(|span| (body_start + i, span))
            });
        let body_end = close.map_or(lines.len(), |(i, _)| i);
        let body = if mark.indent == 0 {
            lines.slice(body_start..body_end)
        } else {
            lines[body_start..body_end]
                .iter()
                .map(|line| line.strip(source, mark.indent))
                .collect()
        };
        let closing = close.map(|(_, span)| span);
        let n = body_end - start + usize::from(closing.is_some());
        let first = lines[start];
        let info = trim(source, mark.run.end..first.content.end);
        let (lang, meta) = if info.is_empty() {
            (None, None)
        } else {
            let end = span_bytes(source, info)
                .iter()
                .position(|b| matches!(b, b' ' | b'\t'))
                .map_or(info.end, |n| info.start + n as u32);
            let meta = trim(source, end..info.end);
            (
                Some(Span::from(info.start..end)),
                (!meta.is_empty()).then_some(meta),
            )
        };
        (
            n,
            BlockEvent::Fence(Box::new(Fence {
                opening: mark.run,
                closing,
                info: (!info.is_empty()).then_some(info),
                lang,
                meta,
                code: CodeSource {
                    lines: body,
                    empty_origin: first.ending().end,
                },
            })),
        )
    }

    fn indented(&self, lines: &[SourceLine]) -> (usize, BlockEvent) {
        let source = self.source;
        let mut n = 1;
        while n < lines.len() && (lines[n].blank(source) || lines[n].indent(source) >= 4) {
            n += 1;
        }
        while n > 1 && lines[n - 1].blank(source) {
            n -= 1;
        }
        let body = lines[..n].iter().map(|l| l.strip(source, 4)).collect();
        (
            n,
            BlockEvent::IndentedCode(Box::new(CodeSource {
                lines: body,
                empty_origin: lines[0].content.start,
            })),
        )
    }

    fn paragraph<const MDX: bool>(
        &mut self,
        lines: &[SourceLine],
        start: usize,
        lookahead: &mut BlockLookahead,
    ) -> (usize, BlockEvent) {
        let source = self.source;
        #[cfg(feature = "mdx")]
        let (text, rows) = lookahead
            .projected
            .as_ref()
            .map_or((source, lines), |view| view.from(start));
        #[cfg(feature = "mdx")]
        let mut cursor = rows[0].content.start as usize;
        let mut n = 1;
        while let Some(&line) = lines.get(n) {
            let markdown =
                || paragraph_continuation(source, lines[n - 1], line, &self.options.syntax);
            let next = match MDX {
                #[cfg(feature = "mdx")]
                true => {
                    let boundary = match crate::mdx::continues_paragraph(text, &rows[n..]) {
                        Some(true) => ParagraphContinuation::Text,
                        Some(false) => ParagraphContinuation::End(None),
                        None => markdown(),
                    };
                    if !matches!(boundary, ParagraphContinuation::Text)
                        && let Some(end) = crate::mdx::continued_inline(text, rows, n, &mut cursor)
                    {
                        n = end;
                        continue;
                    }
                    boundary
                }
                _ => markdown(),
            };
            match next {
                ParagraphContinuation::Text => {}
                ParagraphContinuation::End(Some(b'{' | b'$'))
                    if lookahead
                        .delimited
                        .at(source, &lines[n..], start + n, &self.options.syntax)
                        .is_none_or(|block| !block.interrupts_paragraph()) => {}
                ParagraphContinuation::End(_) => break,
                ParagraphContinuation::Heading(level, closing) => {
                    return (
                        n + 1,
                        BlockEvent::Heading(Heading {
                            level,
                            opening: (0..0).into(),
                            closing: Some(closing),
                        }),
                    );
                }
                ParagraphContinuation::Table(header) => {
                    if n == 1 {
                        return self.table(lines, start, header, &mut lookahead.delimited);
                    }
                    // The header already passed the paragraph interruption rules.
                    // Dispatching it again could turn a numbered cell into a list.
                    lookahead.table = Some(header);
                    n -= 1;
                    break;
                }
            }
            n += 1;
        }
        (n, BlockEvent::Paragraph)
    }
}

/// Span of a nonempty sequence of lines, including internal line endings.
pub fn extent(lines: &[SourceLine]) -> Span {
    Span::from(lines[0].start()..lines[lines.len() - 1].content.end)
}

/// Trim leading and trailing spaces and tabs while retaining source offsets.
pub fn trim(source: &str, span: impl Into<Span>) -> Span {
    let span = span.into();
    let bytes = span_bytes(source, span);
    let start = bytes
        .iter()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count();
    let trailing = bytes[start..]
        .iter()
        .rev()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count();
    Span::from(span.start + start as u32..span.end - trailing as u32)
}

#[inline]
fn visible(source: &str, line: SourceLine, dialect: Dialect) -> Option<SourceLine> {
    block_indent(source, line, dialect, 0).map(|(line, _)| line)
}

// Markdown reserves four columns after any required padding for indented
// code. MDX permits any indentation, but lists and fences still need the
// original column count.
#[inline(always)]
fn block_indent(
    source: &str,
    line: SourceLine,
    dialect: Dialect,
    padding: usize,
) -> Option<(SourceLine, usize)> {
    if line.virtual_spaces == 0 && !matches!(line.content_bytes(source).first(), Some(b' ' | b'\t'))
    {
        return Some((line, 0));
    }
    let limit = if dialect == Dialect::Markdown {
        4 + padding
    } else {
        usize::MAX
    };
    let (stripped, width) = line.strip_with_width(source, limit);
    (width < limit).then_some((stripped, width))
}
pub(crate) fn paragraph_inline<'s>(
    source: &str,
    lines: &[SourceLine],
    options: inline::Options<'_, 's>,
) -> &'s [crate::Inline] {
    if let [line] = lines {
        let mut body = *line;
        body.virtual_spaces = 0;
        body.content = trim(source, line.content);
        return inline::parse(source, &[body], options);
    }
    let mut body = Cow::Borrowed(lines);
    for (index, &line) in lines.iter().enumerate() {
        let indented = line.virtual_spaces != 0
            || matches!(line.content_bytes(source).first(), Some(b' ' | b'\t'));
        let mut normalized = if indented {
            line.strip(source, usize::MAX)
        } else {
            line
        };
        if index + 1 == lines.len() {
            normalized.content.end = normalized.content.start
                + normalized
                    .content_text(source)
                    .trim_end_matches([' ', '\t'])
                    .len() as u32;
        }
        if indented || normalized.content.end != line.content.end {
            body.to_mut()[index] = normalized;
        }
    }
    inline::parse(source, &body, options)
}
fn setext(source: &str, line: SourceLine, dialect: Dialect) -> Option<(u8, Span)> {
    if line.lazy {
        return None;
    }
    let span = trim(source, visible(source, line, dialect)?.content);
    let text = span_bytes(source, span);
    let &byte = text.first()?;
    let level = match byte {
        b'=' => 1,
        b'-' => 2,
        _ => return None,
    };
    text.iter().all(|&b| b == byte).then_some((level, span))
}
fn thematic(source: &str, line: SourceLine, dialect: Dialect) -> bool {
    let Some(line) = visible(source, line, dialect) else {
        return false;
    };
    let [mark @ (b'-' | b'*' | b'_'), rest @ ..] = line.content_bytes(source) else {
        return false;
    };
    thematic_tail(*mark, rest)
}

fn thematic_tail(mark: u8, rest: &[u8]) -> bool {
    let mut n = 1;
    for &b in rest {
        if matches!(b, b' ' | b'\t') {
            continue;
        }
        if b != mark {
            return false;
        }
        n += 1;
    }
    n >= 3
}
fn atx(source: &str, line: SourceLine, dialect: Dialect) -> Option<Heading> {
    let line = visible(source, line, dialect)?;
    let bytes = line.content_bytes(source);
    if bytes.first() != Some(&b'#') {
        return None;
    }
    let n = inline::run(bytes, 0, bytes.len());
    if n > 6 || bytes.get(n).is_some_and(|b| !matches!(b, b' ' | b'\t')) {
        return None;
    }
    Some(Heading {
        level: n as u8,
        opening: line.content_prefix(n),
        closing: None,
    })
}

#[derive(Clone, Copy)]
struct FenceMark {
    run: Span,
    byte: u8,
    indent: usize,
}
fn fence_open(source: &str, line: SourceLine, dialect: Dialect) -> Option<FenceMark> {
    let (line, indent) = block_indent(source, line, dialect, 0)?;
    let text = line.content_bytes(source);
    let &byte @ (b'\x60' | b'~') = text.first()? else {
        return None;
    };
    let n = inline::run(text, 0, text.len());
    if n < 3 || byte == b'\x60' && text[n..].contains(&byte) {
        return None;
    }
    Some(FenceMark {
        run: line.content_prefix(n),
        byte,
        indent,
    })
}
fn fence_close(source: &str, line: SourceLine, mark: FenceMark, dialect: Dialect) -> Option<Span> {
    let line = visible(source, line, dialect)?;
    let text = line.content_bytes(source);
    if text.first() != Some(&mark.byte) {
        return None;
    }
    let n = inline::run(text, 0, text.len());
    let width = (mark.run.end - mark.run.start) as usize;
    (n >= width && text[n..].iter().all(|b| matches!(b, b' ' | b'\t')))
        .then_some(line.content_prefix(n))
}

#[inline]
pub(crate) fn quote_marker(source: &str, line: SourceLine, dialect: Dialect) -> Option<SourceLine> {
    if line.lazy {
        return None;
    }
    let start = visible(source, line, dialect)?;
    (start.content_bytes(source).first() == Some(&b'>')).then_some(start)
}

#[inline]
pub(crate) fn quote(source: &str, line: SourceLine, dialect: Dialect) -> Option<SourceLine> {
    let after = quote_marker(source, line, dialect)?.marker(1);
    match after.content_bytes(source).first() {
        Some(b' ') => Some(after.marker(1)),
        Some(b'\t') => Some(after.strip(source, 1)),
        _ => Some(after),
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Marker {
    token: Span,
    pub(crate) body: SourceLine,
    width: usize,
    delimiter: u8,
    number: Option<u32>,
}

impl Marker {
    fn is_thematic(&self, source: &str) -> bool {
        bullet_forms_thematic_break(self.delimiter, self.body.content_bytes(source))
    }

    fn interrupts_paragraph(&self, source: &str, dialect: Dialect) -> bool {
        // CommonMark compares the start number. MDX requires a single
        // digit when interrupting prose, even though a list may start at 01.
        self.number.is_none_or(|number| {
            number == 1 && (dialect == Dialect::Markdown || self.token.end - self.token.start == 2)
        }) && !self.body.blank(source)
    }
}

/// Whether a list bullet and the remaining bytes on its line form a thematic break.
pub fn bullet_forms_thematic_break(bullet: u8, rest: &[u8]) -> bool {
    matches!(bullet, b'-' | b'*') && thematic_tail(bullet, rest)
}

pub(crate) fn list_marker(source: &str, line: SourceLine, dialect: Dialect) -> Option<Marker> {
    let (start, i) = block_indent(source, line, dialect, 0)?;
    let bytes = start.content_bytes(source);
    let first = *bytes.first()?;
    let (n, number) = match first {
        b'-' | b'+' | b'*' => (1, None),
        b'0'..=b'9' => {
            let mut number = 0;
            let mut digits = 0;
            for &byte in bytes
                .iter()
                .take(9)
                .take_while(|byte| byte.is_ascii_digit())
            {
                number = number * 10 + u32::from(byte - b'0');
                digits += 1;
            }
            if !matches!(bytes.get(digits), Some(b'.' | b')')) {
                return None;
            }
            (digits + 1, Some(number))
        }
        _ => return None,
    };
    let token = start.content_prefix(n);
    let after = start.marker(n);
    let (body, pad) = match &bytes[n..] {
        [] => (after, 1),
        [b' ', rest @ ..] if !matches!(rest.first(), Some(b' ' | b'\t')) => (after.marker(1), 1),
        [b' ' | b'\t', ..] => block_indent(source, after, dialect, 1)
            .filter(|(body, _)| !body.content.is_empty())
            .unwrap_or_else(|| (after.strip(source, 1), 1)),
        _ => return None,
    };
    Some(Marker {
        token,
        body,
        width: i + n + pad,
        delimiter: bytes[n - 1],
        number,
    })
}
enum ParagraphContinuation {
    Text,
    End(Option<u8>),
    Heading(u8, Span),
    Table(table::Header),
}

fn paragraph_continuation(
    source: &str,
    previous: SourceLine,
    line: SourceLine,
    syntax: &Syntax,
) -> ParagraphContinuation {
    if line.starts_prose(source) {
        return ParagraphContinuation::Text;
    }
    let first = line.first_content_byte(source);
    if matches!(first, Some(b'-' | b'='))
        && let Some((level, marker)) = setext(source, line, syntax.dialect)
    {
        ParagraphContinuation::Heading(level, marker)
    } else if first.is_none() || !continues_paragraph(source, line, syntax) {
        ParagraphContinuation::End(first)
    } else if !line.lazy
        && table::is_delimiter_start(first)
        && syntax.extensions.tables
        && let Some(header) = table::header(source, previous, line, syntax)
    {
        ParagraphContinuation::Table(header)
    } else {
        ParagraphContinuation::Text
    }
}

/// Whether dedenting a continuation can open a block or turn the preceding
/// text into a heading or table. Pass the lines of the same paragraph.
pub fn indent_protects_paragraph(
    source: &str,
    lines: &[SourceLine],
    index: usize,
    syntax: &Syntax,
) -> bool {
    if syntax.dialect != Dialect::Markdown || index == 0 || index >= lines.len() {
        return false;
    }
    let line = lines[index];
    let indent = line.indent(source);
    if indent < 4 {
        return false;
    }
    let line = line.strip(source, indent);
    // Restoring the container prefix keeps a type 7 HTML tag inside the
    // paragraph. Only a missing prefix would let it start a separate block.
    if line.starts_lazy_html(source) {
        return false;
    }
    let mode = syntax.extensions.block_math;
    match paragraph_continuation(source, lines[index - 1], line, syntax) {
        ParagraphContinuation::Text => false,
        ParagraphContinuation::End(Some(b'$')) if mode == crate::BlockMath::Paired => {
            // Dedenting can expose either end of a pair. Only the first
            // candidate scans forward. All others stop at the previous one.
            lines[..index]
                .iter()
                .rev()
                .chain(&lines[index + 1..])
                .any(|line| {
                    math_open(
                        line.content_text(source).trim_start_matches([' ', '\t']),
                        mode,
                    )
                    .is_some()
                })
        }
        _ => true,
    }
}

/// Whether dedenting two adjacent paragraph lines and restoring container
/// prefixes would turn the second line into a table delimiter.
pub fn normalization_opens_table(
    source: &str,
    previous: SourceLine,
    line: SourceLine,
    syntax: &Syntax,
) -> bool {
    if !line.lazy && syntax.dialect != Dialect::Markdown
        || !table::is_delimiter_start(line.first_content_byte(source))
    {
        return false;
    }
    let indent = line.indent(source);
    let previous_indent = previous.indent(source);
    if !line.lazy && indent < 4 && previous_indent < 4 {
        return false;
    }
    let delimiter = SourceLine {
        lazy: false,
        ..line.strip(source, indent)
    };
    let header = previous.strip(source, previous_indent);
    matches!(
        paragraph_continuation(source, header, delimiter, syntax),
        ParagraphContinuation::Table(_)
    )
}

// A link target immediately after the first closing bracket rules out a
// definition or task marker. Leave escaped labels to the full parser.
#[inline(never)]
fn has_link_target_opener(text: &[u8]) -> bool {
    memchr::memchr2(b']', b'\\', text)
        .is_some_and(|i| matches!(&text[i..], [b']', b'(' | b'[', ..]))
}

impl SourceLine {
    // Recognize only unindented lines that cannot open a non-paragraph
    // block in Markdown. MDX checks module declarations separately.
    #[inline]
    fn starts_prose(self, source: &str) -> bool {
        if self.virtual_spaces != 0 {
            return false;
        }
        let text = self.content_bytes(source);
        match text.first() {
            Some(b'a'..=b'z' | b'A'..=b'Z' | b'(' | b'!' | 0x80..) => true,
            Some(b'`') => !text.starts_with(b"```"),
            Some(b'[') => has_link_target_opener(text),
            _ => false,
        }
    }

    /// Whether this parser ends a paragraph at a type 7 HTML tag because an enclosing
    /// container accepted the line as a lazy continuation.
    pub fn starts_lazy_html(self, source: &str) -> bool {
        self.lazy && complete_html_tag(source, self)
    }

    /// Whether the first non-space text is a description list marker.
    pub fn has_description_marker(self, source: &str) -> bool {
        starts_description(self.content_text(source).trim_start_matches([' ', '\t']))
    }
}

/// Whether text at a term boundary starts a description.
pub fn starts_description(text: &str) -> bool {
    matches!(text.as_bytes(), [b':'] | [b':', b' ' | b'\t', ..])
}

fn can_continue(source: &str, line: SourceLine, syntax: &Syntax) -> bool {
    !line.blank(source) && !interrupts(source, line, syntax, |_| true)
}
// Both unmarked container continuations and table rows exclude all list
// markers, but a delimited extension must first claim a complete block.
fn can_continue_row(
    source: &str,
    line: SourceLine,
    syntax: &Syntax,
    opens_block: impl FnOnce(SourceLine) -> bool,
) -> bool {
    // Even an empty item or a list starting after one can open a sibling block.
    !line.blank(source)
        && !interrupts(source, line, syntax, opens_block)
        && list_marker(source, line, syntax.dialect).is_none()
}
fn continues_paragraph(source: &str, line: SourceLine, syntax: &Syntax) -> bool {
    can_continue(source, line, syntax) && !line.starts_lazy_html(source)
}
fn interrupts(
    source: &str,
    line: SourceLine,
    syntax: &Syntax,
    opens_block: impl FnOnce(SourceLine) -> bool,
) -> bool {
    let dialect = syntax.dialect;
    let Some(v) = visible(source, line, dialect) else {
        return false;
    };
    let s = v.content_text(source);
    let Some(&b) = s.as_bytes().first() else {
        return false;
    };
    match b {
        #[cfg(feature = "mdx")]
        b'<' | b'{'
            if dialect == Dialect::Mdx
                && let Some(inline) =
                    crate::mdx::continues_on_line(source, v, syntax.extensions.liquid) =>
        {
            !inline
        }
        b'{' => syntax.extensions.liquid && liquid_block_delimiter(s).is_some() && opens_block(v),
        b'[' => syntax.extensions.footnotes && starts_footnote_definition(s),
        b'$' => math_open(s, syntax.extensions.block_math).is_some() && opens_block(v),
        b'>' => true,
        b'#' => {
            let run = s.bytes().take_while(|&b| b == b'#').count();
            run <= 6
                && s.as_bytes()
                    .get(run)
                    .is_none_or(|b| matches!(b, b' ' | b'\t'))
        }
        b'\x60' | b'~' => fence_open(source, v, dialect).is_some(),
        b'-' | b'*' | b'_' | b'+' | b'0'..=b'9' => {
            thematic(source, v, dialect)
                || list_marker(source, v, dialect)
                    .is_some_and(|marker| marker.interrupts_paragraph(source, dialect))
        }
        b'<' => html_interrupts_paragraph(s),
        _ => false,
    }
}

pub use swc_next_front_matter::is_closing_line as is_front_matter_closing_line;

/// The delimiter and trimmed language tag on a potential front matter opening line.
pub fn front_matter_opener(line: &str, style: FrontMatterStyle) -> Option<(&str, &str)> {
    let (delimiter, tag) = swc_next_front_matter::opener(line)?;
    let accepted = match style {
        FrontMatterStyle::Off => false,
        FrontMatterStyle::Yaml => tag.is_empty() && delimiter == "---",
        FrontMatterStyle::Toml => tag.is_empty() && delimiter == "+++",
        FrontMatterStyle::YamlAndToml => tag.is_empty(),
        // A bare delimiter may open metadata. Extra dashes in a thematic
        // break are not a language tag, even if another delimiter follows.
        FrontMatterStyle::Tagged => {
            tag.is_empty() || !thematic(line, SourceLine::single(line), Dialect::Markdown)
        }
    };
    accepted.then_some((delimiter, tag))
}

fn frontmatter(
    source: &str,
    lines: &[SourceLine],
    style: FrontMatterStyle,
) -> Option<(usize, BlockEvent)> {
    let (mark, language) = front_matter_opener(lines[0].content_text(source), style)?;
    let i = lines[1..]
        .iter()
        .position(|line| is_front_matter_closing_line(line.content_text(source), mark, language))?
        + 1;
    let body = Span::from(lines[0].ending().end..lines[i].raw.start);
    Some((
        i + 1,
        BlockEvent::FrontMatter(FrontMatter {
            opening: lines[0].content_prefix(3),
            closing: lines[i].content_prefix(3),
            body,
        }),
    ))
}

// A table claims its header before the paragraph's leading definitions are
// extracted. This applies to the opening line as well as any continuation.
fn is_table_header(
    source: &str,
    line: SourceLine,
    following: Option<SourceLine>,
    syntax: &Syntax,
) -> bool {
    following.is_some_and(|next| {
        table::is_delimiter_start(next.first_content_byte(source))
            && matches!(
                paragraph_continuation(source, line, next, syntax),
                ParagraphContinuation::Table(_)
            )
    })
}

fn definition_continuation(
    source: &str,
    line: SourceLine,
    following: Option<SourceLine>,
    syntax: &Syntax,
) -> bool {
    continues_paragraph(source, line, syntax)
        && setext(source, line, syntax.dialect).is_none()
        && !is_table_header(source, line, following, syntax)
}

/// Whether an unindented line can interrupt an open paragraph.
pub fn interrupts_paragraph(text: &str, syntax: &Syntax) -> bool {
    let line = SourceLine::single(text);
    interrupts(text, line, syntax, |_| true)
}

/// Whether the contents of a single line can continue a link definition without opening a block.
pub fn can_continue_link_definition(text: &str, syntax: &Syntax) -> bool {
    let line = SourceLine::single(text);
    definition_continuation(text, line, None, syntax)
}

fn parse_definition(
    source: &str,
    lines: &[SourceLine],
    syntax: &Syntax,
) -> Option<(usize, Definition)> {
    let first_text = lines[0]
        .content_text(source)
        .trim_start_matches([' ', '\t']);
    if !first_text.starts_with('[')
        || is_table_header(source, lines[0], lines.get(1).copied(), syntax)
    {
        return None;
    }
    let continuation = |index| {
        let line = *lines.get(index)?;
        definition_continuation(source, line, lines.get(index + 1).copied(), syntax).then_some(line)
    };
    let mut input = inline::Input::for_inlines(source, &lines[..1], &mut Default::default());
    let start = input.text.len() - input.text.trim_start_matches([' ', '\t']).len();
    let mut close = start + 1;
    let mut n = 1;
    loop {
        if close - (start + 1) > link::MAX_LABEL_BYTES {
            return None;
        }
        let bytes = input.text.as_bytes();
        match bytes.get(close) {
            Some(b'\\') if close + 1 < bytes.len() => close += 2,
            Some(b'[') => return None,
            Some(b']') => break,
            Some(_) => close += 1,
            None => {
                let line = continuation(n)?;
                input.push_line(source, lines[0], line);
                n += 1;
            }
        }
    }
    if input.text.as_bytes().get(close + 1) != Some(&b':')
        || link::check_label(&input.text[start + 1..close]).is_err()
    {
        return None;
    }

    let after = close + 2;
    let mut begin = link::skip_space(input.text.as_bytes(), after);
    if begin == input.text.len() {
        let line = continuation(n)?;
        input.push_line(source, lines[0], line);
        n += 1;
        begin = link::skip_space(input.text.as_bytes(), begin);
    }
    let destination = link::destination(input.text.as_bytes(), begin).ok()?;
    if destination.is_empty() {
        return None;
    }
    let destination = input.span(destination.start, destination.end);
    let (used, title) = definition_title(source, lines, destination.end, n, continuation)?;
    Some((
        used,
        Definition {
            brackets: [input.span(start, start + 1), input.span(close, close + 1)],
            separator: input.span(close + 1, after),
            label: input.span(start + 1, close),
            identifier: link::identifier(&input.text[start + 1..close]),
            destination,
            title,
        },
    ))
}

fn definition_title(
    source: &str,
    lines: &[SourceLine],
    destination_end: u32,
    mut used: usize,
    continuation: impl Fn(usize) -> Option<SourceLine>,
) -> Option<(usize, Option<Span>)> {
    let mut body = Span::from(destination_end..lines[used - 1].content.end);
    let mut start = trim(source, body).start;
    // Only a title starting on a later line can fail without rejecting the definition.
    let fallback = (start == body.end).then_some((used, None));
    if fallback.is_some() {
        let Some(line) = lines.get(used).and_then(|line| {
            link::title_closer(line.first_content_byte(source)?)?;
            continuation(used)
        }) else {
            return fallback;
        };
        body = line.content;
        start = trim(source, body).start;
        used += 1;
    } else if start == destination_end {
        return None;
    }
    let close = link::title_closer(source.as_bytes()[start as usize])?;
    body.start = start + 1;
    // A title has no line-count limit. Its delimiters cannot cross a
    // line ending, so scan each projected line without joining the body.
    loop {
        let bytes = span_bytes(source, body);
        match link::delimited_end(bytes, 0, close) {
            Ok(end) if link::skip_space(bytes, end) == bytes.len() => {
                return Some((used, Some(Span::from(start..body.start + end as u32))));
            }
            Err(at) if at == bytes.len() => {}
            _ => return fallback,
        }
        let Some(line) = continuation(used) else {
            return fallback;
        };
        body = line.content;
        used += 1;
    }
}

fn html_block(source: &str, lines: &[SourceLine], dialect: Dialect) -> Option<(usize, BlockEvent)> {
    let first = visible(source, lines[0], dialect)?;
    #[cfg(feature = "mdx")]
    if dialect == Dialect::Mdx && crate::mdx::starts_tag(first.content_text(source)) {
        return None;
    }
    let s = first.content_text(source).trim_end_matches([' ', '\t']);
    if let Some(content) = s.strip_prefix("<!--").and_then(|s| s.strip_suffix("-->")) {
        let kind = match content.trim() {
            "prettier-ignore" => Some(Ignore::Next),
            "prettier-ignore-start" => Some(Ignore::Start),
            "prettier-ignore-end" => Some(Ignore::End),
            _ => None,
        };
        if let Some(kind) = kind {
            return Some((1, BlockEvent::Ignore(kind)));
        }
    }
    let mode = html_mode(s)?;
    let includes_closer = matches!(mode, HtmlEnd::Marker(_) | HtmlEnd::RawTag);
    let n = lines
        .iter()
        .position(|&line| mode.closes_on(source, line))
        .map_or(lines.len(), |i| i + usize::from(includes_closer));
    Some((n, BlockEvent::Html))
}

/// The label at the start of a line immediately after a block quote marker when alerts are enabled.
pub fn alert_label(text: &str) -> Option<&str> {
    let (name, tail) = text.strip_prefix("[!")?.split_once(']')?;
    (["NOTE", "TIP", "CAUTION", "WARNING", "IMPORTANT"]
        .iter()
        .any(|label| name.eq_ignore_ascii_case(label))
        && tail
            .as_bytes()
            .first()
            .is_none_or(|b| matches!(b, b' ' | b'\t')))
    .then_some(name)
}

/// Whether the line content begins with a footnote definition marker such as `[^label]:`.
pub fn starts_footnote_definition(text: &str) -> bool {
    footnote_label(text).is_some()
}

fn footnote_label(text: &str) -> Option<&str> {
    let rest = text.strip_prefix("[^")?;
    let after = crate::footnote::scan_label(rest.as_bytes()).ok()?;
    (rest.as_bytes().get(after) == Some(&b':')).then(|| &rest[..after - 1])
}

impl Parser<'_> {
    fn description_list(
        &mut self,
        lines: &[SourceLine],
        depth: usize,
    ) -> Option<(usize, BlockEvent)> {
        let source = self.source;
        let syntax = &self.options.syntax;
        let marker = |line: SourceLine| -> Option<SourceLine> {
            let line = visible(source, line, syntax.dialect)?;
            (!line.lazy && line.has_description_marker(source)).then_some(line)
        };
        let skip_blanks = |start: usize| {
            start
                + lines[start..]
                    .iter()
                    .take_while(|line| line.blank(source))
                    .count()
        };
        // Bound the lookahead to one candidate paragraph. A blank before the
        // first definition is permitted, but it cannot connect unrelated terms.
        let terms_end = |start: usize| -> Option<(usize, usize)> {
            let mut end = start;
            while let Some(&line) = lines.get(end) {
                if !can_continue(source, line, syntax)
                    || marker(line).is_some()
                    || setext(source, line, syntax.dialect).is_some()
                    || is_table_header(source, line, lines.get(end + 1).copied(), syntax)
                {
                    break;
                }
                end += 1;
            }
            if end == start {
                return None;
            }
            let definition = skip_blanks(end);
            marker(*lines.get(definition)?)?;
            Some((end, definition))
        };
        let mut groups = 0;
        let mut count = 0;
        let mut group = terms_end(0)?;
        self.reserve_container();
        loop {
            let (term_end, definition) = group;
            let entry = self.reserve_container();
            let terms = term_end - count;
            self.records
                .extend(lines[count..term_end].iter().map(|&line| Block {
                    lines: line.into(),
                    kind: BlockEvent::Term,
                }));
            count = definition;
            let mut descriptions = 0;
            loop {
                // A blank can separate descriptions of one term. Consume
                // the gap only when another marker follows.
                let begin = skip_blanks(count);
                let Some(start) = lines.get(begin).and_then(|&line| marker(line)) else {
                    break;
                };
                let colon = start.content_prefix(1);
                let first = start.marker(1);
                let pad = first.indent(source).clamp(1, 4);
                let mut body = vec![first.strip(source, pad)];
                let mut body_indent = pad + 1;
                count = begin + 1;
                for (i, &next) in lines.iter().enumerate().skip(count) {
                    if next.blank(source) {
                        continue;
                    }
                    // Blank lines belong to the definition only when the next
                    // block starts at least four columns in.
                    let after_blank = i > count;
                    let required = if after_blank { 4 } else { 2 };
                    if next.indent(source) < required {
                        break;
                    }
                    if after_blank {
                        body_indent = 4;
                    }
                    body.extend(
                        lines[count..=i]
                            .iter()
                            .map(|line| line.strip(source, body_indent)),
                    );
                    count = i + 1;
                }
                let slot = self.reserve_container();
                let (_, children) =
                    self.blocks_in(body.into(), depth + 1, BlockScope::Nested, None);
                self.records[slot].kind = BlockEvent::Description {
                    marker: colon,
                    span: extent(&lines[begin..count]),
                    children,
                };
                descriptions += 1;
            }
            self.records[entry].kind = BlockEvent::Entry {
                terms,
                descriptions,
            };
            groups += 1;
            let next = skip_blanks(count);
            // A subsequent term has the same precedence as the first one.
            // Leave a leading reference definition to the outer block parser.
            if lines
                .get(next)
                .and_then(|line| line.first_content_byte(source))
                == Some(b'[')
                && parse_definition(source, &lines[next..], syntax).is_some()
            {
                break;
            }
            let Some(next_group) = terms_end(next) else {
                break;
            };
            group = next_group;
            count = next;
        }
        Some((count, BlockEvent::DescriptionList(groups)))
    }
}
