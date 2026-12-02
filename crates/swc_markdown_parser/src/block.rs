mod container;
mod html;
mod table;

use std::{borrow::Cow, cell::Cell, collections::HashMap};

use self::container::ContainerCursor;
use self::html::{HtmlEnd, complete_html_tag, html_mode};
pub use self::html::{html_interrupts_paragraph, is_standalone_html_tag};
pub use self::table::is_table_delimiter_row;
use crate::ItemBlocks;
use crate::{
    Block, BlockExtension, BlockKind, Code, Definition, DefinitionEntry, Description,
    DescriptionEntry, Dialect, Fence, FrontMatter, Heading, Ignore, ParseOptions, RecoveryReason,
    SourceLine, SourceLines, Span, Task, inline, link,
};
use std::sync::Arc;

pub(crate) struct Parser<'a> {
    source: &'a str,
    options: ParseOptions,
    reference_definitions: Option<&'a HashMap<String, usize>>,
    /// Reused to collect one container's projected rows before building its children.
    projected_lines: Vec<SourceLine>,
    inline_scratch: inline::PendingNodes,
    inline_store: &'a mut crate::inline_store::InlineStore,
    pub needs_reference_lookup: Cell<bool>,
    pub definitions: Vec<DefinitionEntry>,
    pub first_definitions: HashMap<String, usize>,
}

enum BlockScope<'a> {
    Document,
    Nested,
    ListItem(&'a mut Option<Task>),
    Footnote,
}

impl<'a> Parser<'a> {
    pub fn new(
        source: &'a str,
        options: ParseOptions,
        inline_store: &'a mut crate::inline_store::InlineStore,
    ) -> Self {
        Self {
            source,
            options,
            inline_store,
            inline_scratch: Default::default(),
            reference_definitions: None,
            projected_lines: Vec::new(),
            needs_reference_lookup: Cell::new(false),
            definitions: Vec::new(),
            first_definitions: HashMap::new(),
        }
    }

    pub fn with_reference_definitions(mut self, definitions: &'a HashMap<String, usize>) -> Self {
        self.reference_definitions = Some(definitions);
        self
    }

    fn inline_options(&mut self) -> inline::Options<'_> {
        inline::Options {
            parse: self.options,
            store: self.inline_store,
            scratch: &mut self.inline_scratch,
            references: match self.reference_definitions {
                Some(definitions) => inline::References::Indexed(definitions),
                None => inline::References::Pending(&self.needs_reference_lookup),
            },
        }
    }

    pub fn blocks(&mut self, lines: SourceLines) -> Vec<Block> {
        self.blocks_in(lines, 0, BlockScope::Document, None)
            .1
            .into_vec()
    }

    fn blocks_in(
        &mut self,
        lines: SourceLines,
        depth: usize,
        scope: BlockScope<'_>,
        mut containers: Option<ContainerCursor<'_>>,
    ) -> (usize, ItemBlocks) {
        let source = self.source;
        // Final blank rows can separate items. Only an open fence, possibly
        // inside another item or footnote, owns them as literal content.
        let end = match scope {
            BlockScope::ListItem(_) | BlockScope::Footnote => lines
                .iter()
                .rposition(|line| !line.blank(source))
                .map_or(1, |i| i + 1),
            _ => lines.len(),
        };
        let root = matches!(scope, BlockScope::Document);
        let mut first_task = match scope {
            BlockScope::ListItem(task) => Some(task),
            _ => None,
        };
        let mut result = ItemBlocks::new();
        let mut liquid = LiquidBlocks::default();
        let mut last_description = None;
        let mut p = 0;
        let mut definition_paragraph = false;
        while p < end {
            let rest = &lines[p..end];
            let line = lines[p];
            let first = line.first_content_byte(source);
            let (n, kind) = if depth >= self.options.max_nesting {
                (rest.len(), BlockKind::Recovery(RecoveryReason::Nesting))
            } else if definition_paragraph && continues_paragraph(source, line) {
                // Leading definitions are removed from the open paragraph. Its
                // remaining lines still follow paragraph continuation rules.
                self.definition(rest)
                    .unwrap_or_else(|| self.paragraph(rest, p, &mut liquid))
            } else if first.is_none() {
                (
                    1 + rest[1..].iter().take_while(|l| l.blank(source)).count(),
                    BlockKind::Blank,
                )
            } else if let Some(front) = (root && p == 0)
                .then(|| frontmatter(source, rest, self.options.dialect))
                .flatten()
            {
                front
            } else if line.indent(source) >= 4 {
                self.indented(rest)
            } else if matches!(first, Some(b'\x60' | b'~'))
                && let Some(mark) = fence_open(source, line)
            {
                self.fence(&lines, p, mark)
            } else if first == Some(b'#')
                && let Some(head) = atx(source, line, self.inline_options())
            {
                (1, BlockKind::Heading(head))
            } else if matches!(first, Some(b'*' | b'_' | b'-')) && thematic(source, line) {
                (1, BlockKind::ThematicBreak)
            } else if first == Some(b'>')
                && let Some(inner) = quote(source, line)
            {
                self.quote(
                    rest,
                    depth,
                    inner,
                    containers.as_mut().map(|scan| scan.at(p)),
                )
            } else if matches!(first, Some(b'*' | b'+' | b'-' | b'0'..=b'9'))
                && let Some(marker) = list_marker(source, line)
            {
                self.list(
                    &lines[p..],
                    depth,
                    marker,
                    containers.as_mut().map(|scan| scan.at(p)),
                )
            } else if first == Some(b'[')
                && let Some(special) = self.footnote_definition(&lines[p..], depth)
            {
                special
            } else if first == Some(b'$')
                && let Some(special) = self.display_math(rest)
            {
                special
            } else if first == Some(b'[')
                && let Some(definition) = self.definition(rest)
            {
                definition
            } else if first == Some(b'<')
                && let Some(special) = html_block(source, rest)
            {
                special
            } else if first == Some(b'{')
                && let Some(special) = liquid.block(source, rest, p)
            {
                special
            } else if self.options.dialect == Dialect::Extended
                && p < *last_description.get_or_insert_with(|| {
                    p + rest
                        .iter()
                        .rposition(|line| line.first_content_byte(source) == Some(b':'))
                        .unwrap_or(0)
                })
                && let Some(list) = self.description_list(rest, depth)
            {
                list
            } else {
                self.paragraph(rest, p, &mut liquid)
            };
            definition_paragraph = matches!(kind, BlockKind::Definition(_));
            if p == 0 && n == lines.len() {
                return (
                    n,
                    smallvec::smallvec![self.finish_block(lines, kind, first_task)],
                );
            }
            let block_lines = if n == 1 {
                line.into()
            } else {
                lines.slice(p..p + n)
            };
            result.push(self.finish_block(block_lines, kind, first_task.take()));
            p += n;
        }
        (p, result)
    }

    #[inline(always)]
    fn finish_block(
        &mut self,
        mut lines: SourceLines,
        mut kind: BlockKind,
        first_task: Option<&mut Option<Task>>,
    ) -> Block {
        if let BlockKind::Paragraph(children) = &mut kind {
            if let Some(task) = first_task {
                *task = container::strip_task(self.source, &mut lines);
            }
            *children = paragraph_inline(self.source, &lines, self.inline_options());
        }
        Block {
            span: extent(&lines),
            lines,
            kind,
        }
    }

    fn definition(&mut self, lines: &[SourceLine]) -> Option<(usize, BlockKind)> {
        let (n, definition) = parse_definition(self.source, lines)?;
        let definition = Arc::new(definition);
        if self.reference_definitions.is_none() {
            self.first_definitions
                .entry(definition.identifier.clone())
                .or_insert(self.definitions.len());
            self.definitions.push(DefinitionEntry {
                span: extent(&lines[..n]),
                definition: definition.clone(),
            });
        }
        Some((n, BlockKind::Definition(definition)))
    }

    fn fence(&self, lines: &SourceLines, start: usize, mark: FenceMark) -> (usize, BlockKind) {
        let source = self.source;
        let body_start = start + 1;
        let close = lines[body_start..]
            .iter()
            .enumerate()
            .find_map(|(i, &line)| {
                fence_close(source, line, mark.byte, mark.run.len())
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
        let info = trim(source, Span::new(mark.run.end, first.content.end));
        let (lang, meta) = if info.is_empty() {
            (None, None)
        } else {
            let end = info
                .text(source)
                .bytes()
                .position(|b| matches!(b, b' ' | b'\t'))
                .map_or(info.end, |n| info.start + n);
            let meta = trim(source, Span::new(end, info.end));
            (
                Some(Span::new(info.start, end)),
                (!meta.is_empty()).then_some(meta),
            )
        };
        (
            n,
            BlockKind::Fence(Box::new(Fence {
                opening: mark.run,
                closing,
                info: (!info.is_empty()).then_some(info),
                lang,
                meta,
                code: Code::from_lines(source, body, first.ending.end),
            })),
        )
    }

    fn indented(&self, lines: &[SourceLine]) -> (usize, BlockKind) {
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
            BlockKind::IndentedCode(Box::new(Code::from_lines(
                source,
                body,
                lines[0].content.start,
            ))),
        )
    }

    fn paragraph(
        &mut self,
        lines: &[SourceLine],
        start: usize,
        liquid: &mut LiquidBlocks,
    ) -> (usize, BlockKind) {
        let source = self.source;
        let mut n = 1;
        while let Some(&line) = lines.get(n) {
            match paragraph_continuation(source, lines[n - 1], line) {
                ParagraphContinuation::Text => {}
                // Only these two openers need the remaining projected lines
                // to distinguish a block from inline text.
                ParagraphContinuation::End(Some(b'{'))
                    if liquid.block(source, &lines[n..], start + n).is_none() => {}
                ParagraphContinuation::End(Some(b'$'))
                    if self.options.dialect == Dialect::Extended
                        && self.math_delimiters(&lines[n..]).is_none() => {}
                ParagraphContinuation::End(_) => break,
                ParagraphContinuation::Heading(level, closing) => {
                    let children = paragraph_inline(source, &lines[..n], self.inline_options());
                    return (
                        n + 1,
                        BlockKind::Heading(Heading {
                            level,
                            opening: None,
                            closing: Some(closing),
                            children,
                        }),
                    );
                }
                ParagraphContinuation::Table(header) => {
                    if n == 1 {
                        return self.table(lines, header);
                    }
                    // The last paragraph line is the header of the next block.
                    n -= 1;
                    break;
                }
            }
            n += 1;
        }
        // Parse the inlines after removing a task marker in the first paragraph of a list item.
        (n, BlockKind::Paragraph(crate::InlineNodes::default()))
    }
}

fn extent(lines: &[SourceLine]) -> Span {
    Span::new(lines[0].start(), lines[lines.len() - 1].content.end)
}

fn trim(source: &str, span: Span) -> Span {
    let bytes = span.bytes(source);
    let start = bytes
        .iter()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count();
    let trailing = bytes[start..]
        .iter()
        .rev()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count();
    Span::new(span.start + start, span.end - trailing)
}
#[inline]
fn visible(source: &str, line: SourceLine) -> Option<SourceLine> {
    if line.virtual_spaces == 0 && !matches!(line.content.bytes(source).first(), Some(b' ' | b'\t'))
    {
        return Some(line);
    }
    let stripped = line.strip(source, 4);
    (stripped.column - line.column < 4).then_some(stripped)
}
fn paragraph_inline(
    source: &str,
    lines: &[SourceLine],
    options: inline::Options<'_>,
) -> crate::InlineNodes {
    let mut body = Cow::Borrowed(lines);
    for (index, &line) in lines.iter().enumerate() {
        let indent = line.indent(source);
        let mut normalized = if indent == 0 {
            line
        } else {
            line.strip(source, indent)
        };
        if index + 1 == lines.len() {
            normalized.content.end = normalized.content.start
                + normalized
                    .content
                    .text(source)
                    .trim_end_matches([' ', '\t'])
                    .len();
        }
        if indent != 0 || normalized.content.end != line.content.end {
            body.to_mut()[index] = normalized;
        }
    }
    inline::parse_with_original_lines(source, &body, lines, options)
}
fn setext(source: &str, line: SourceLine) -> Option<(u8, Span)> {
    if line.lazy {
        return None;
    }
    let span = trim(source, visible(source, line)?.content);
    let text = span.text(source).as_bytes();
    let &byte = text.first()?;
    let level = match byte {
        b'=' => 1,
        b'-' => 2,
        _ => return None,
    };
    text.iter().all(|&b| b == byte).then_some((level, span))
}
fn thematic(source: &str, line: SourceLine) -> bool {
    let Some(line) = visible(source, line) else {
        return false;
    };
    let mut bytes = line
        .content
        .text(source)
        .bytes()
        .filter(|b| !matches!(b, b' ' | b'\t'));
    let Some(mark @ (b'-' | b'*' | b'_')) = bytes.next() else {
        return false;
    };
    let mut n = 1;
    for b in bytes {
        if b != mark {
            return false;
        }
        n += 1;
    }
    n >= 3
}
fn atx(source: &str, line: SourceLine, options: inline::Options<'_>) -> Option<Heading> {
    let mut line = visible(source, line)?;
    let bytes = line.content.text(source).as_bytes();
    if bytes.first() != Some(&b'#') {
        return None;
    }
    let n = inline::run(bytes, 0, bytes.len());
    if n > 6 || bytes.get(n).is_some_and(|b| !matches!(b, b' ' | b'\t')) {
        return None;
    }
    let opening = Span::new(line.content.start, line.content.start + n);
    line = line.marker(n);
    let after = line.content;
    line.content = trim(source, after);
    let value = line.content.text(source);
    let rest = value.trim_end_matches('#');
    let closing = (rest.len() != value.len() && (rest.is_empty() || rest.ends_with([' ', '\t'])))
        .then(|| Span::new(line.content.start + rest.len(), line.content.end));
    if let Some(close) = closing {
        line.content = trim(source, Span::new(line.content.start, close.start));
    }
    Some(Heading {
        level: n as u8,
        opening: Some(opening),
        closing,
        children: inline::parse(source, &[line], options),
    })
}

#[derive(Clone, Copy)]
struct FenceMark {
    run: Span,
    byte: u8,
    indent: usize,
}
fn fence_open(source: &str, line: SourceLine) -> Option<FenceMark> {
    let indent = line.indent(source);
    let line = visible(source, line)?;
    let text = line.content.text(source).as_bytes();
    let &byte @ (b'\x60' | b'~') = text.first()? else {
        return None;
    };
    let n = inline::run(text, 0, text.len());
    if n < 3 || byte == b'\x60' && text[n..].contains(&byte) {
        return None;
    }
    Some(FenceMark {
        run: Span::new(line.content.start, line.content.start + n),
        byte,
        indent,
    })
}
fn fence_close(source: &str, line: SourceLine, byte: u8, width: usize) -> Option<Span> {
    let line = visible(source, line)?;
    let text = line.content.text(source).as_bytes();
    if text.first() != Some(&byte) {
        return None;
    }
    let n = inline::run(text, 0, text.len());
    (n >= width && text[n..].iter().all(|b| matches!(b, b' ' | b'\t')))
        .then_some(Span::new(line.content.start, line.content.start + n))
}

#[inline]
pub(crate) fn quote_marker(source: &str, line: SourceLine) -> Option<SourceLine> {
    if line.lazy {
        return None;
    }
    let start = visible(source, line)?;
    (start.content.bytes(source).first() == Some(&b'>')).then_some(start)
}

#[inline]
pub(crate) fn quote(source: &str, line: SourceLine) -> Option<SourceLine> {
    let after = quote_marker(source, line)?.marker(1);
    match after.content.bytes(source).first() {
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
    number: Option<u64>,
}
pub(crate) fn list_marker(source: &str, line: SourceLine) -> Option<Marker> {
    let start = visible(source, line)?;
    let i = start.column - line.column;
    let bytes = start.content.bytes(source);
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
                number = number * 10 + u64::from(byte - b'0');
                digits += 1;
            }
            if !matches!(bytes.get(digits), Some(b'.' | b')')) {
                return None;
            }
            (digits + 1, Some(number))
        }
        _ => return None,
    };
    if bytes.get(n).is_some_and(|b| !matches!(b, b' ' | b'\t')) {
        return None;
    }
    let token = Span::new(start.content.start, start.content.start + n);
    let after = start.marker(n);
    let stripped = after.strip(source, 5);
    let indent = stripped.column - after.column;
    let (body, pad) = if (1..=4).contains(&indent) && !stripped.content.is_empty() {
        (stripped, indent)
    } else {
        (after.strip(source, 1), 1)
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
) -> ParagraphContinuation {
    let first = line.first_content_byte(source);
    if matches!(first, Some(b'-' | b'='))
        && let Some((level, marker)) = setext(source, line)
    {
        ParagraphContinuation::Heading(level, marker)
    } else if first.is_none() || !continues_paragraph(source, line) {
        ParagraphContinuation::End(first)
    } else if !line.lazy
        && table::is_delimiter_start(first)
        && let Some(header) = table::header(source, previous, line)
    {
        ParagraphContinuation::Table(header)
    } else {
        ParagraphContinuation::Text
    }
}

impl SourceLine {
    /// Whether this parser ends a paragraph at a type 7 HTML tag because an enclosing
    /// container accepted the line as a lazy continuation.
    pub fn starts_lazy_html(self, source: &str) -> bool {
        self.lazy && complete_html_tag(source, self)
    }

    /// Whether removing this continuation's indentation would open a Markdown
    /// block or turn the previous paragraph line into a heading or table.
    pub fn indent_protects_paragraph(self, source: &str, previous: SourceLine) -> bool {
        let indent = self.indent(source);
        indent >= 4
            && !matches!(
                paragraph_continuation(source, previous, self.strip(source, indent)),
                ParagraphContinuation::Text
            )
    }

    /// Whether dedenting both lines and writing explicit container prefixes would
    /// turn this paragraph continuation into a table delimiter.
    pub fn normalization_opens_table(self, source: &str, previous: SourceLine) -> bool {
        if !table::is_delimiter_start(self.first_content_byte(source)) {
            return false;
        }
        let indent = self.indent(source);
        let previous_indent = previous.indent(source);
        if !self.lazy && indent < 4 && previous_indent < 4 {
            return false;
        }
        let delimiter = Self {
            lazy: false,
            ..self.strip(source, indent)
        };
        let header = previous.strip(source, previous_indent);
        matches!(
            paragraph_continuation(source, header, delimiter),
            ParagraphContinuation::Table(_)
        )
    }
}

fn can_continue(source: &str, line: SourceLine) -> bool {
    !line.blank(source) && !interrupts(source, line)
}
fn lazy_candidate(source: &str, line: SourceLine) -> bool {
    // Even an empty item or a list starting after one can open a sibling block.
    can_continue(source, line) && list_marker(source, line).is_none()
}
fn continues_paragraph(source: &str, line: SourceLine) -> bool {
    can_continue(source, line) && !line.starts_lazy_html(source)
}
fn interrupts(source: &str, line: SourceLine) -> bool {
    let Some(v) = visible(source, line) else {
        return false;
    };
    let s = v.content.text(source);
    let Some(&b) = s.as_bytes().first() else {
        return false;
    };
    match b {
        b'{' => liquid_block_delimiter(s).is_some(),
        b'[' => starts_footnote_definition(s),
        b'$' => math_open(s).is_some(),
        b'>' => true,
        b'#' => {
            let run = s.bytes().take_while(|&b| b == b'#').count();
            run <= 6
                && s.as_bytes()
                    .get(run)
                    .is_none_or(|b| matches!(b, b' ' | b'\t'))
        }
        b'\x60' | b'~' => fence_open(source, line).is_some(),
        b'-' | b'*' | b'_' | b'+' | b'0'..=b'9' => {
            thematic(source, line)
                || list_marker(source, line)
                    .is_some_and(|m| m.number.is_none_or(|n| n == 1) && !m.body.blank(source))
        }
        b'<' => html_interrupts_paragraph(s),
        _ => false,
    }
}

/// Whether a line without its ending closes front matter with the given opener and language tag.
pub fn is_front_matter_closing_line(line: &str, opening: &str, explicit_language: &str) -> bool {
    let line = line.trim_end_matches([' ', '\t']);
    line == opening || opening == "---" && matches!(explicit_language, "" | "yaml") && line == "..."
}

/// The delimiter and trimmed language tag on a potential front matter opening line.
pub fn front_matter_opener(line: &str, dialect: Dialect) -> Option<(&str, &str)> {
    let (delimiter, remainder) = line.split_at_checked(3)?;
    if !matches!(delimiter, "---" | "+++") {
        return None;
    }
    let language = remainder.trim();
    let valid = match dialect {
        Dialect::Markdown => language
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
        Dialect::Extended => remainder.trim_matches([' ', '\t']).is_empty(),
    };
    valid.then_some((delimiter, language))
}

fn frontmatter(source: &str, lines: &[SourceLine], dialect: Dialect) -> Option<(usize, BlockKind)> {
    let (mark, language) = front_matter_opener(lines[0].content.text(source), dialect)?;
    let i = lines[1..]
        .iter()
        .position(|line| is_front_matter_closing_line(line.content.text(source), mark, language))?
        + 1;
    let body = Span::new(lines[0].ending.end, lines[i].raw.start);
    Some((
        i + 1,
        BlockKind::FrontMatter(FrontMatter {
            opening: Span::new(lines[0].content.start, lines[0].content.start + 3),
            closing: Span::new(lines[i].content.start, lines[i].content.start + 3),
            body,
        }),
    ))
}

fn definition_continuation(source: &str, line: SourceLine, following: Option<SourceLine>) -> bool {
    continues_paragraph(source, line)
        && setext(source, line).is_none()
        && !following.is_some_and(|next| {
            table::is_delimiter_start(next.first_content_byte(source))
                && matches!(
                    paragraph_continuation(source, line, next),
                    ParagraphContinuation::Table(_)
                )
        })
}

/// Whether an unindented line can interrupt an open paragraph.
pub fn interrupts_paragraph(text: &str) -> bool {
    let line = SourceLine::new(Span::new(0, text.len()), Span::new(text.len(), text.len()));
    interrupts(text, line)
}

/// Whether the contents of a single line can continue a link definition without opening a block.
pub fn can_continue_link_definition(text: &str) -> bool {
    let line = SourceLine::new(Span::new(0, text.len()), Span::new(text.len(), text.len()));
    definition_continuation(text, line, None)
}

const DEFINITION_LOOKAHEAD: usize = 32;

fn parse_definition(source: &str, lines: &[SourceLine]) -> Option<(usize, Definition)> {
    let first_text = lines[0]
        .content
        .text(source)
        .trim_start_matches([' ', '\t']);
    if !first_text.starts_with('[') {
        return None;
    }
    let continuation = |index| {
        let line = *lines.get(index)?;
        definition_continuation(source, line, lines.get(index + 1).copied()).then_some(line)
    };
    let mut input = inline::Input::for_inlines(source, &lines[..1]);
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
                let line = continuation(n).filter(|_| n < DEFINITION_LOOKAHEAD)?;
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
        let line = continuation(n).filter(|_| n < DEFINITION_LOOKAHEAD)?;
        input.push_line(source, lines[0], line);
        n += 1;
        begin = link::skip_space(input.text.as_bytes(), begin);
    }
    let destination = link::destination(input.text.as_bytes(), begin).ok()?;
    if destination.is_empty() {
        return None;
    }
    let (used, title) =
        definition_title(source, lines, &mut input, destination.end, n, continuation)?;
    Some((
        used,
        Definition {
            brackets: [input.span(start, start + 1), input.span(close, close + 1)],
            separator: input.span(close + 1, after),
            label: input.span(start + 1, close),
            identifier: link::identifier(&input.text[start + 1..close]),
            destination: input.span(destination.start, destination.end),
            title,
        },
    ))
}

fn definition_title<'a>(
    source: &'a str,
    lines: &[SourceLine],
    input: &mut inline::Input<'a>,
    destination_end: usize,
    mut used: usize,
    continuation: impl Fn(usize) -> Option<SourceLine>,
) -> Option<(usize, Option<Span>)> {
    let mut start = link::skip_space(input.text.as_bytes(), destination_end);
    // Only a title starting on a later line can fail without rejecting the definition.
    let fallback = (start == input.text.len()).then_some((used, None));
    let limit = if fallback.is_some() {
        let Some(line) = lines.get(used).and_then(|line| {
            link::title_closer(line.first_content_byte(source)?)?;
            continuation(used)
        }) else {
            return fallback;
        };
        let limit = used + DEFINITION_LOOKAHEAD;
        input.push_line(source, lines[0], line);
        used += 1;
        start = link::skip_space(input.text.as_bytes(), start);
        limit
    } else if start != destination_end {
        DEFINITION_LOOKAHEAD
    } else {
        return None;
    };
    let close = link::title_closer(*input.text.as_bytes().get(start)?)?;
    let mut following = (used..limit).map_while(continuation);
    let mut pos = start + 1;
    loop {
        let bytes = input.text.as_bytes();
        match link::delimited_end(bytes, pos, close) {
            Ok(end) if link::skip_space(bytes, end) == bytes.len() => {
                return Some((used, Some(input.span(start, end))));
            }
            Err(at) if at == bytes.len() => pos = at,
            _ => return fallback,
        }
        let Some(line) = following.next() else {
            return fallback;
        };
        input.push_line(source, lines[0], line);
        used += 1;
    }
}

fn html_block(source: &str, lines: &[SourceLine]) -> Option<(usize, BlockKind)> {
    let first = visible(source, lines[0])?;
    let s = first.content.text(source).trim_end_matches([' ', '\t']);
    if let Some(content) = s.strip_prefix("<!--").and_then(|s| s.strip_suffix("-->")) {
        let kind = match content.trim() {
            "prettier-ignore" => Some(Ignore::Next),
            "prettier-ignore-start" => Some(Ignore::Start),
            "prettier-ignore-end" => Some(Ignore::End),
            _ => None,
        };
        if let Some(kind) = kind {
            return Some((1, BlockKind::Ignore(kind)));
        }
    }
    let mode = html_mode(s)?;
    let includes_closer = matches!(mode, HtmlEnd::Marker(_) | HtmlEnd::RawTag);
    let n = lines
        .iter()
        .position(|&line| mode.closes_on(source, line))
        .map_or(lines.len(), |i| i + usize::from(includes_closer));
    Some((n, BlockKind::Html))
}

#[derive(Default)]
struct LiquidBlocks {
    // Every opener up to the next delimiter shares its row and closing span.
    // A delimiter followed by more text keeps each of those openers inline.
    next: [Option<(usize, Option<Span>)>; 2],
}

impl LiquidBlocks {
    fn block(
        &mut self,
        source: &str,
        lines: &[SourceLine],
        row: usize,
    ) -> Option<(usize, BlockKind)> {
        let first = visible(source, lines[0])?;
        let delimiter = liquid_block_delimiter(first.content.text(source))?;
        let slot = &mut self.next[usize::from(delimiter == "}}")];
        let (end, closing) = slot.filter(|&(end, _)| end >= row).unwrap_or_else(|| {
            let next = lines
                .iter()
                .enumerate()
                .find_map(|(i, line)| {
                    let (prefix, tail) = line.content.text(source).split_once(delimiter)?;
                    let start = line.content.start + prefix.len();
                    let closing = tail
                        .trim()
                        .is_empty()
                        .then(|| Span::new(start, start + delimiter.len()));
                    Some((row + i, closing))
                })
                .unwrap_or((usize::MAX, None));
            *slot = Some(next);
            next
        });
        let closing = closing?;
        let opening = Span::new(first.content.start, first.content.start + 2);
        Some((
            end - row + 1,
            BlockKind::Extension(BlockExtension::Liquid { opening, closing }),
        ))
    }
}

fn math_open(text: &str) -> Option<usize> {
    let width = text.bytes().take_while(|b| *b == b'$').count();
    (width >= 2 && !text[width..].contains('$')).then_some(width)
}

/// Whether the first physical line starts with a display math opener.
pub fn starts_display_math(text: &str) -> bool {
    text.starts_with('$')
        && math_open(text.split(['\r', '\n']).next().unwrap_or_default()).is_some()
}

/// The label at the start of a line immediately after a block quote marker in Extended Markdown.
pub fn alert_label(text: &str) -> Option<&str> {
    let (name, tail) = text.strip_prefix("[!")?.split_once(']')?;
    (matches!(name, "NOTE" | "TIP" | "CAUTION" | "WARNING" | "IMPORTANT")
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

/// The closing delimiter for a potential Liquid block at the start of the text.
/// Non-whitespace after the first closing delimiter keeps the tag inline.
pub fn liquid_block_delimiter(text: &str) -> Option<&'static str> {
    let close = if text.starts_with("{%") {
        "%}"
    } else if text.starts_with("{{") {
        "}}"
    } else {
        return None;
    };
    text.split_once(close)
        .is_none_or(|(_, tail)| tail.trim().is_empty())
        .then_some(close)
}

impl Parser<'_> {
    fn footnote_definition(
        &mut self,
        lines: &[SourceLine],
        depth: usize,
    ) -> Option<(usize, BlockKind)> {
        let first = visible(self.source, lines[0])?;
        let label = footnote_label(first.content.text(self.source))?;
        let label = Span::new(
            first.content.start + 2,
            first.content.start + 2 + label.len(),
        );
        let after = first.marker(label.len() + 4);
        Some(self.footnote(lines, after, label, depth))
    }

    fn math_delimiters(&self, lines: &[SourceLine]) -> Option<(Span, Option<(usize, Span)>)> {
        let first = visible(self.source, lines[0])?;
        let text = first.content.text(self.source);
        let extended = self.options.dialect == Dialect::Extended;
        let width = math_open(text)?;
        if extended && text.trim_end_matches([' ', '\t']) != "$$" {
            return None;
        }
        let opening = Span::new(first.content.start, first.content.start + width);
        let closing = lines[1..]
            .iter()
            .take_while(|l| !extended || !l.blank(self.source))
            .enumerate()
            .find_map(|(i, line)| {
                let span = trim(self.source, visible(self.source, *line)?.content);
                let text = span.text(self.source);
                (text.len() >= width
                    && (!extended || text.len() == width)
                    && text.bytes().all(|b| b == b'$'))
                .then_some((i + 1, span))
            });
        if extended && closing.is_none() {
            return None;
        }
        Some((opening, closing))
    }

    fn display_math(&self, lines: &[SourceLine]) -> Option<(usize, BlockKind)> {
        let (opening, closing) = self.math_delimiters(lines)?;
        let meta = trim(self.source, Span::new(opening.end, lines[0].content.end));
        let body_end = closing.map_or(lines.len(), |(i, _)| i);
        let indent = lines[0].indent(self.source);
        let body = lines[1..body_end]
            .iter()
            .map(|l| l.strip(self.source, indent))
            .collect();
        Some((
            body_end + usize::from(closing.is_some()),
            BlockKind::Extension(BlockExtension::Math {
                opening,
                closing: closing.map(|(_, span)| span),
                meta: (!meta.is_empty()).then_some(meta),
                body,
            }),
        ))
    }

    fn description_list(
        &mut self,
        lines: &[SourceLine],
        depth: usize,
    ) -> Option<(usize, BlockKind)> {
        let source = self.source;
        let marker = |line: SourceLine| -> Option<SourceLine> {
            let line = visible(source, line)?;
            let s = line.content.text(source).as_bytes();
            (!line.lazy
                && s.first() == Some(&b':')
                && s.get(1).is_none_or(|b| matches!(b, b' ' | b'\t')))
            .then_some(line)
        };
        // Bound the lookahead to one candidate paragraph. A blank before the
        // first definition is permitted, but it cannot connect unrelated terms.
        let terms_end = |start: usize| -> Option<(usize, usize)> {
            let mut end = start;
            while let Some(&line) = lines.get(end) {
                if !can_continue(source, line)
                    || marker(line).is_some()
                    || setext(source, line).is_some()
                {
                    break;
                }
                end += 1;
            }
            if end == start {
                return None;
            }
            let definition = end + lines[end..].iter().take_while(|l| l.blank(source)).count();
            marker(*lines.get(definition)?)?;
            Some((end, definition))
        };
        let mut groups = Vec::new();
        let mut count = 0;
        let mut group = terms_end(0)?;
        loop {
            let (term_end, definition) = group;
            let terms = lines[count..term_end]
                .iter()
                .map(|line| {
                    let line = std::slice::from_ref(line);
                    Block {
                        span: extent(line),
                        lines: line.into(),
                        kind: BlockKind::Paragraph(paragraph_inline(
                            source,
                            line,
                            self.inline_options(),
                        )),
                    }
                })
                .collect();
            count = definition;
            let mut descriptions = Vec::new();
            while let Some(start) = lines.get(count).and_then(|&line| marker(line)) {
                let colon = Span::new(start.content.start, start.content.start + 1);
                let first = start.marker(1);
                let pad = first.indent(source).clamp(1, 4);
                let mut body = vec![first.strip(source, pad)];
                let mut body_indent = pad + 1;
                let begin = count;
                count += 1;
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
                descriptions.push(Description {
                    marker: colon,
                    span: extent(&lines[begin..count]),
                    blocks: self
                        .blocks_in(body.into(), depth + 1, BlockScope::Nested, None)
                        .1
                        .into_vec(),
                });
            }
            groups.push(DescriptionEntry {
                terms,
                descriptions,
            });
            let next = count
                + lines[count..]
                    .iter()
                    .take_while(|l| l.blank(source))
                    .count();
            let Some(next_group) = terms_end(next) else {
                break;
            };
            group = next_group;
            count = next;
        }
        Some((
            count,
            BlockKind::Extension(BlockExtension::DescriptionList { entries: groups }),
        ))
    }
}
