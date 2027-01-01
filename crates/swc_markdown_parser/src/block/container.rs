//! Project physical lines into quotes, list items and footnotes, sharing the
//! open-container and leaf state needed to recognize unmarked paragraph continuations.

use std::{collections::HashMap, iter, range::Range};

use smallvec::SmallVec;

use super::{
    BlockScope, FenceMark, HtmlEnd, Marker, ParagraphContinuation, Parser, alert_label,
    can_continue, can_continue_row, complete_html_tag,
    delimited::{DelimitedBlock, DelimitedBlocks, MathFence},
    extent, fence_close, fence_open, html_mode, interrupts, liquid_block_delimiter, list_marker,
    paragraph_continuation, quote, table, visible,
};
use crate::{
    Block, BlockEvent, Dialect, MAX_DEPTH, SourceLine, SourceLines, Span, Syntax, Task,
    source::span_bytes,
};

impl Parser<'_> {
    pub(super) fn quote(
        &mut self,
        mut input: ContainerInput<'_>,
        depth: usize,
        first: SourceLine,
        parent: Option<ContainerCursor<'_>>,
    ) -> (usize, BlockEvent) {
        let syntax = self.options.syntax;
        let (label, first) = quote_body(self.source, first, syntax);
        let prefix = ContainerPrefix::Quote(syntax.dialect);
        self.reserve_container();
        // A label-only marker belongs to the alert itself. Start its children
        // on the next explicitly quoted row, including a real blank row.
        let (consumed, children) = if label.is_some() && first.blank(self.source) {
            if let Some(&line) = input.lines.get(1)
                && let Some(next) = prefix.strip(self.source, line)
            {
                let body = self.container_body(input.at(1), depth, prefix, next, None);
                (1 + body.consumed, body.children)
            } else {
                (1, 0)
            }
        } else {
            let body = self.container_body(input, depth, prefix, first, parent);
            (body.consumed, body.children)
        };
        let kind = match label {
            Some(label) => BlockEvent::Alert { label, children },
            None => BlockEvent::Quote(children),
        };
        (consumed, kind)
    }

    pub(super) fn list(
        &mut self,
        mut input: ContainerInput<'_>,
        depth: usize,
        first: Marker,
        mut parent: Option<ContainerCursor<'_>>,
    ) -> (usize, BlockEvent) {
        let source = self.source;
        let lines = input.lines;
        self.reserve_container();
        let mut items = 0;
        let mut p = 0;
        let mut mark = first;
        let mut consumed;
        loop {
            let slot = self.reserve_container();
            let body = self.container_body(
                input.at(p),
                depth,
                ContainerPrefix::ListItem(mark.width),
                mark.body,
                parent.as_mut().map(|scan| scan.at(p)),
            );
            consumed = p + body.consumed;
            self.records[slot].kind = BlockEvent::Item {
                span: extent(&lines[p..consumed]),
                marker: mark.token,
                task: body.task,
                children: body.children,
            };
            items += 1;
            p += body.scanned;
            let Some(next) = body.next_item else { break };
            if next.delimiter != first.delimiter || next.is_thematic(source) {
                break;
            }
            mark = next;
        }
        (
            consumed,
            BlockEvent::List {
                start: first.number,
                items,
            },
        )
    }

    #[inline(always)]
    fn container_body(
        &mut self,
        mut input: ContainerInput<'_>,
        depth: usize,
        prefix: ContainerPrefix,
        first: SourceLine,
        parent: Option<ContainerCursor<'_>>,
    ) -> ContainerBody {
        let source = self.source;
        let lines = input.lines;
        let mut local = None;
        let mut parent = parent.filter(|cursor| cursor.opened(depth));
        let body = &mut self.projected_lines;
        body.clear();
        body.push(first);
        let mut next_item = None;
        let mut empty_item = matches!(prefix, ContainerPrefix::ListItem(_)) && first.blank(source);
        for (i, &line) in lines.iter().enumerate().skip(1) {
            if empty_item && i > 1 && !line.blank(source) {
                next_item = list_marker(source, line, self.options.syntax.dialect);
                break;
            }
            let child = if let Some(child) = prefix.strip(source, line) {
                child
            } else {
                // Even an empty item or a new ordered sequence closes the
                // current item. Keep its marker for the enclosing list.
                let Some(byte) = line.first_content_byte(source) else {
                    break;
                };
                if matches!(byte, b'-' | b'+' | b'*' | b'0'..=b'9')
                    && let Some(marker) = list_marker(source, line, self.options.syntax.dialect)
                {
                    next_item = Some(marker);
                    break;
                }
                // A blank row closes any open paragraph, so no local scan
                // is needed to rule out a lazy continuation after it.
                if parent.is_none() && body[i - 1].blank(source) {
                    break;
                }
                // Only definite interrupts can skip container projection.
                // MDX flow and delimited blocks require the following lines.
                let mdx_flow =
                    self.options.syntax.dialect != Dialect::Markdown && matches!(byte, b'{' | b'<');
                if !mdx_flow && interrupts(source, line, &self.options.syntax, |_| false) {
                    break;
                }
                let shared = parent.as_mut().and_then(|cursor| {
                    let accepted = cursor.lazy_at(source, i, depth);
                    (!cursor.scan.reached_limit).then_some(accepted)
                });
                if shared.is_none() {
                    parent = None;
                }
                // A local scan is needed for a potentially lazy row when no
                // ancestor scan reaches far enough to classify it.
                let accepted = shared.unwrap_or_else(|| {
                    local
                        .get_or_insert_with(|| {
                            ContainerScan::new(depth, prefix, first, self.options.syntax)
                        })
                        .cursor(input.at(0))
                        .lazy_at(source, i, depth)
                });
                if !accepted {
                    break;
                }
                SourceLine { lazy: true, ..line }
            };
            empty_item = empty_item && child.blank(source);
            body.push(child);
        }
        let scanned = body.len();
        // Blank rows can separate items. Keep them available to an open
        // fence, but exclude them from ordinary block lookahead.
        let end = match prefix {
            ContainerPrefix::Quote(_) => scanned,
            ContainerPrefix::ListItem(_) | ContainerPrefix::Footnote => body
                .iter()
                .rposition(|line| !line.blank(source))
                .map_or(1, |i| i + 1),
        };
        // If every row starts with ordinary prose, no block opener, setext
        // underline, table delimiter or description marker can split the body.
        // Inline parsing still waits for definitions. MDX has other openers.
        if depth + 1 < self.options.limits.max_nesting
            && self.options.syntax.dialect == Dialect::Markdown
            && first.starts_prose(source)
            && body[1..end].iter().all(|line| line.starts_prose(source))
        {
            let lines = if end == 1 {
                first.into()
            } else {
                SourceLines::from(&body[..end])
            };
            self.records.push(Block {
                lines,
                kind: BlockEvent::Paragraph,
            });
            return ContainerBody {
                scanned,
                next_item,
                consumed: end,
                children: 1,
                task: None,
            };
        }
        let shared = parent
            .or_else(|| local.as_mut().map(|scan| scan.cursor(input)))
            .filter(|cursor| !cursor.scan.records.is_empty() && !cursor.scan.reached_limit);
        let body = SourceLines::from(body.as_slice());
        let mut task = None;
        let (consumed, children) =
            if matches!(prefix, ContainerPrefix::Quote(_)) && shared.is_none() {
                (scanned, self.quoted_body(body, depth + 1))
            } else {
                let scope = match prefix {
                    ContainerPrefix::Quote(_) => BlockScope::Nested,
                    ContainerPrefix::ListItem(_) => BlockScope::ListItem {
                        end,
                        task: &mut task,
                    },
                    ContainerPrefix::Footnote => BlockScope::Footnote { end },
                };
                self.blocks_in(body, depth + 1, scope, shared)
            };
        ContainerBody {
            scanned,
            next_item,
            consumed,
            children,
            task,
        }
    }

    /// Explicit quote markers shared by every row form a chain of single-child
    /// blocks. Materialize each level's source lines without rescanning its body.
    fn quoted_body(&mut self, lines: SourceLines, depth: usize) -> usize {
        let ends = self.shared_quote_markers(&lines, depth);
        if ends.is_empty() {
            return self.blocks_in(lines, depth, BlockScope::Nested, None).1;
        }

        // Project every level directly from the same input. Each projected row
        // accounts for at least one distinct marker byte in the source.
        let rows = lines.len();
        let count = ends.len();
        let projected: SourceLines = (0..rows * count)
            .map(|i| lines[i % rows].marker(ends[i / rows]))
            .collect();
        let layer = |i: usize| projected.slice(i * rows..(i + 1) * rows);
        self.records.push(Block {
            lines,
            kind: BlockEvent::Quote(1),
        });
        self.records.extend((0..count - 1).map(|i| Block {
            lines: layer(i),
            kind: BlockEvent::Quote(1),
        }));
        let last = self.records.len() - 1;
        let (_, children) =
            self.blocks_in(layer(count - 1), depth + count, BlockScope::Nested, None);
        self.records[last].kind = BlockEvent::Quote(children);
        1
    }

    fn shared_quote_markers(&self, lines: &[SourceLine], depth: usize) -> SmallVec<[usize; 4]> {
        let source = self.source;
        let first = lines[0];
        let mut ends = SmallVec::new();
        if first.lazy || first.virtual_spaces != 0 || first.first_content_byte(source) != Some(b'>')
        {
            return ends;
        }
        let spelling = first.content_bytes(source);
        let mut line = first;
        while depth + ends.len() < self.options.limits.max_nesting {
            let Some(inner) = quote(source, line, self.options.syntax.dialect) else {
                break;
            };
            // A tab's width depends on the original column. An alert consumes its label.
            if span_bytes(source, line.content.start..inner.content.start).contains(&b'\t')
                || self.options.syntax.extensions.alerts
                    && alert_label_span(source, inner).is_some()
            {
                break;
            }
            ends.push((inner.content.start - first.content.start) as usize);
            line = inner;
        }
        for &row in &lines[1..] {
            let Some(&end) = ends.last() else { break };
            if row.lazy || row.virtual_spaces != 0 {
                ends.clear();
                break;
            }
            let text = row.content_bytes(source);
            if !text.starts_with(&spelling[..end]) {
                let common = text
                    .iter()
                    .zip(&spelling[..end])
                    .take_while(|(a, b)| a == b)
                    .count();
                ends.truncate(ends.partition_point(|&end| end <= common));
            }
            // A bare final marker may consume an optional space or tab on this row.
            if let Some(&end) = ends.last()
                && spelling[end - 1] == b'>'
                && matches!(text.get(end), Some(b' ' | b'\t'))
            {
                ends.pop();
            }
        }
        ends
    }

    pub(super) fn footnote_definition(
        &mut self,
        input: ContainerInput<'_>,
        depth: usize,
        parent: Option<ContainerCursor<'_>>,
    ) -> Option<(usize, BlockEvent)> {
        let (label, first_body) =
            footnote_open(self.source, input.lines[0], self.options.syntax.dialect)?;
        self.definition_index
            .footnotes
            .insert(crate::link::lookup_key(crate::span_text(
                self.source,
                label,
            )));
        self.reserve_container();
        let body = self.container_body(input, depth, ContainerPrefix::Footnote, first_body, parent);
        Some((
            body.consumed,
            BlockEvent::Footnote {
                label,
                children: body.children,
            },
        ))
    }
}

fn footnote_open(source: &str, line: SourceLine, dialect: Dialect) -> Option<(Span, SourceLine)> {
    let first = visible(source, line, dialect)?;
    let label = super::footnote_label(first.content_text(source))?;
    let start = first.content.start + 2;
    let after = first.marker_with_columns(label.len() + 4, label.chars().count() + 4);
    // Only continuation lines need a four-column prefix.
    Some((
        Span::from(start..start + label.len() as u32),
        after.strip(source, usize::MAX),
    ))
}

fn alert_label_span(source: &str, line: SourceLine) -> Option<Span> {
    if line.virtual_spaces != 0 {
        return None;
    }
    let label = alert_label(line.content_text(source))?;
    let start = line.content.start + 2;
    Some(Span::from(start..start + label.len() as u32))
}

fn quote_body(source: &str, line: SourceLine, syntax: Syntax) -> (Option<Span>, SourceLine) {
    if syntax.extensions.alerts
        && let Some(label) = alert_label_span(source, line)
    {
        return (
            Some(label),
            line.marker((label.end - label.start) as usize + 3),
        );
    }
    (None, line)
}

impl Marker {
    pub(crate) fn continuation(&self, source: &str, line: SourceLine) -> Option<SourceLine> {
        ContainerPrefix::ListItem(self.width).strip(source, line)
    }
}

pub(super) fn strip_task(source: &str, lines: &mut SourceLines) -> Option<Task> {
    let mut line = *lines.first()?;
    if line.first_content_byte(source) != Some(b'[') {
        return None;
    }
    line = line.strip(source, line.indent(source));
    let bytes = line.content_bytes(source);
    let checked = match bytes.get(..3)? {
        b"[ ]" => false,
        b"[x]" | b"[X]" => true,
        _ => return None,
    };
    if bytes.get(3).is_some_and(|b| !matches!(b, b' ' | b'\t')) {
        return None;
    }
    let marker = line.content_prefix(3);
    let remainder = line.marker(3);
    let remainder = remainder.strip(source, remainder.indent(source));
    if remainder.blank(source) {
        if lines.len() == 1 {
            return None;
        }
        lines.skip_first();
    } else {
        lines[0] = remainder;
    }
    Some(Task { marker, checked })
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum ContainerPrefix {
    Quote(Dialect),
    ListItem(usize),
    Footnote,
}
impl ContainerPrefix {
    fn strip(self, source: &str, line: SourceLine) -> Option<SourceLine> {
        // After an enclosing prefix is missing, the rest of the row belongs
        // to the open paragraph, including indentation resembling an item prefix.
        if line.lazy {
            return None;
        }
        let width = match self {
            Self::Quote(dialect) => return quote(source, line, dialect),
            Self::Footnote => 4,
            Self::ListItem(width) => width,
        };
        // A short blank line can continue either container. In a footnote
        // strip only a complete prefix, so any literal whitespace on a line
        // without one remains part of the body.
        let (body, consumed) = line.strip_with_width(source, width);
        if consumed == width {
            return Some(body);
        }
        body.content.is_empty().then_some(match self {
            Self::Footnote => line,
            _ => body,
        })
    }
}

enum OpenLeaf {
    None,
    EmptyItem,
    /// The last content line may become a table header.
    Paragraph(SourceLine),
    Table,
    Fence(FenceMark),
    Html(HtmlEnd),
    Math(MathFence),
    Delimited {
        end: usize,
        prose: bool,
    },
}

struct ContainerBody {
    /// Trailing blanks can separate sibling list items without belonging to the last item.
    scanned: usize,
    next_item: Option<Marker>,
    consumed: usize,
    children: usize,
    task: Option<Task>,
}

/// Liquid lookahead is reusable across siblings with the same prefix projection.
/// The owning block pass gives all entries a single source-line coordinate space.
#[derive(Default)]
pub(super) struct ProjectedDelimiters {
    liquid: Option<HashMap<SmallVec<[ContainerPrefix; 2]>, DelimitedBlocks>>,
}

impl ProjectedDelimiters {
    fn liquid(&mut self, prefixes: impl Iterator<Item = ContainerPrefix>) -> &mut DelimitedBlocks {
        self.liquid
            .get_or_insert_with(HashMap::new)
            .entry(prefixes.collect())
            .or_default()
    }
}

/// A suffix of the block pass's lines and its shared delimiter lookahead.
pub(super) struct ContainerInput<'a> {
    pub(super) lines: &'a [SourceLine],
    start: usize,
    delimiters: &'a mut ProjectedDelimiters,
}

impl<'a> ContainerInput<'a> {
    pub(super) fn new(
        lines: &'a [SourceLine],
        start: usize,
        delimiters: &'a mut ProjectedDelimiters,
    ) -> Self {
        Self {
            lines,
            start,
            delimiters,
        }
    }

    fn at(&mut self, offset: usize) -> ContainerInput<'_> {
        ContainerInput::new(&self.lines[offset..], self.start + offset, self.delimiters)
    }
}

pub(super) struct ContainerCursor<'a> {
    scan: &'a mut ContainerScan,
    input: ContainerInput<'a>,
    row: usize,
}

impl ContainerCursor<'_> {
    pub(super) fn at(&mut self, offset: usize) -> ContainerCursor<'_> {
        ContainerCursor {
            scan: self.scan,
            input: self.input.at(0),
            row: self.row + offset,
        }
    }

    fn lazy_at(&mut self, source: &str, offset: usize, depth: usize) -> bool {
        let level = (depth - self.scan.depth) as u8;
        matches!(self.record(source, offset), ContainerLine::Lazy(range) if range.contains(&level))
    }

    // Share only a previously scanned opener. A fresh subtree can scan its own
    // projected lines if a leaf consumes different syntax (e.g. a reference definition).
    fn opened(&self, depth: usize) -> bool {
        let level = (depth - self.scan.depth) as u8;
        !self.scan.reached_limit
            && matches!(self.scan.records.get(self.row), Some(ContainerLine::Opened(range)) if range.contains(&level))
    }

    fn record(&mut self, source: &str, offset: usize) -> &ContainerLine {
        let row = self.row + offset;
        let scan = &mut self.scan;
        while scan.records.len() <= row {
            let i = scan.records.len();
            let preceding = &self.input.lines[..i];
            let mut input = self.input.at(i);
            let line = input.lines[0];
            let record = if i == 0 {
                scan.observe(source, scan.first, preceding, &mut input);
                ContainerLine::Opened(scan.levels_from(0))
            } else if let Some(child) = scan.root.strip(source, line) {
                scan.observe(source, child, preceding, &mut input)
            } else if scan.continue_paragraph(source, line, &mut input, 0) {
                ContainerLine::Lazy(scan.levels_from(0))
            } else {
                ContainerLine::None
            };
            scan.records.push(record);
        }
        &scan.records[row]
    }
}

enum ContainerLine {
    None,
    Opened(Range<u8>),
    Lazy(Range<u8>),
}

/// One forward scan for a container and its nested quotes and list items. The
/// AST builder can revisit earlier rows at another depth without replaying their prefixes.
struct ContainerScan {
    depth: usize,
    root: ContainerPrefix,
    first: SourceLine,
    syntax: Syntax,
    stack: Vec<ContainerPrefix>,
    leaf: OpenLeaf,
    /// An apparent setext heading may consist entirely of link definitions.
    definition_start: Option<(usize, SourceLine)>,
    records: Vec<ContainerLine>,
    reached_limit: bool,
}

impl ContainerScan {
    fn new(depth: usize, prefix: ContainerPrefix, first: SourceLine, syntax: Syntax) -> Self {
        Self {
            depth,
            root: prefix,
            first,
            syntax,
            stack: Vec::new(),
            leaf: OpenLeaf::None,
            definition_start: None,
            records: Vec::new(),
            reached_limit: false,
        }
    }

    fn levels_from(&self, start: usize) -> Range<u8> {
        // Level zero is the root. The stack contains only its descendants.
        (start as u8..(1 + self.stack.len()) as u8).into()
    }

    fn cursor<'a>(&'a mut self, input: ContainerInput<'a>) -> ContainerCursor<'a> {
        ContainerCursor {
            scan: self,
            input,
            row: 0,
        }
    }

    fn continue_paragraph(
        &mut self,
        source: &str,
        line: SourceLine,
        input: &mut ContainerInput<'_>,
        matched: usize,
    ) -> bool {
        if !matches!(self.leaf, OpenLeaf::Paragraph(_)) {
            return false;
        }
        #[cfg(feature = "mdx")]
        if let Some(leaf) = self.mdx_flow(source, line, input) {
            self.leaf = leaf;
            return !matches!(self.leaf, OpenLeaf::None);
        }
        // A block on the unmarked row would belong to the last matched
        // ancestor. Look for its closer at that margin, not inside the
        // container whose prefix is missing.
        if !can_continue_row(source, line, &self.syntax, |visible| {
            self.delimited_block(source, visible, input, matched)
                .is_some()
                // A closer in the paragraph's own projection would become
                // active if the omitted opening prefix were restored.
                || self.delimited_block(source, visible, input, 1 + self.stack.len())
                    .is_some()
        }) {
            return false;
        }
        self.leaf = if complete_html_tag(source, line) {
            OpenLeaf::Html(HtmlEnd::CompleteTag)
        } else {
            OpenLeaf::Paragraph(line)
        };
        true
    }

    #[cfg(feature = "mdx")]
    fn mdx_flow(
        &self,
        source: &str,
        line: SourceLine,
        input: &ContainerInput<'_>,
    ) -> Option<OpenLeaf> {
        if self.syntax.dialect != Dialect::Mdx
            || !matches!(line.first_content_byte(source), Some(b'<' | b'{'))
        {
            return None;
        }
        let text = visible(source, line, self.syntax.dialect)?.content_text(source);
        if !text.starts_with('{') && !crate::mdx::starts_tag(text) {
            return None;
        }
        // Leave Liquid blocks and inline filters to the shared scan. An
        // MDX object followed by JSX still takes priority over Liquid.
        if self.syntax.extensions.liquid
            && (text.starts_with("{{") || text.starts_with("{%"))
            && (liquid_block_delimiter(text).is_some() || crate::mdx::expression(text).is_none())
        {
            return None;
        }
        let following = self.project_lines(source, &input.lines[1..], 1 + self.stack.len());
        Some(match crate::mdx::container_flow(source, text, following) {
            (0, true) => OpenLeaf::Paragraph(line),
            (0, false) => OpenLeaf::None,
            (n, prose) => OpenLeaf::Delimited {
                end: input.start + n,
                prose,
            },
        })
    }

    fn observe(
        &mut self,
        source: &str,
        mut line: SourceLine,
        preceding: &[SourceLine],
        input: &mut ContainerInput<'_>,
    ) -> ContainerLine {
        for i in 0..self.stack.len() {
            let Some(child) = self.stack[i].strip(source, line) else {
                if self.continue_paragraph(source, line, input, i + 1) {
                    return ContainerLine::Lazy(self.levels_from(1 + i));
                }
                self.stack.truncate(i);
                self.leaf = OpenLeaf::None;
                break;
            };
            line = child;
        }
        // Inside an opaque leaf, only its enclosing containers and its own
        // terminator have meaning. A list or quote marker in its body is literal.
        match self.leaf {
            OpenLeaf::EmptyItem if line.blank(source) => {
                // A second blank row closes a marker-only item. Its indent
                // must not be subtracted from the following sibling block.
                self.stack.pop();
                self.leaf = OpenLeaf::None;
                return ContainerLine::None;
            }
            OpenLeaf::Html(mode) => {
                if mode.closes_on(source, line) {
                    self.leaf = OpenLeaf::None;
                }
                return ContainerLine::None;
            }
            OpenLeaf::Fence(mark) => {
                if fence_close(source, line, mark, self.syntax.dialect).is_some() {
                    self.leaf = OpenLeaf::None;
                }
                return ContainerLine::None;
            }
            OpenLeaf::Math(fence) => {
                if fence.closing(source, line).is_some() {
                    self.leaf = OpenLeaf::None;
                }
                return ContainerLine::None;
            }
            OpenLeaf::Delimited { end, prose } => {
                if input.start == end {
                    self.leaf = if prose {
                        OpenLeaf::Paragraph(line)
                    } else {
                        OpenLeaf::None
                    };
                }
                return ContainerLine::None;
            }
            OpenLeaf::Table
                if table::is_body_row(source, line, &self.syntax, |visible| {
                    self.delimited_block(source, visible, input, 1 + self.stack.len())
                        .is_some()
                }) =>
            {
                return ContainerLine::None;
            }
            OpenLeaf::Paragraph(previous) => {
                #[cfg(feature = "mdx")]
                if let Some(leaf) = self.mdx_flow(source, line, input) {
                    self.leaf = leaf;
                    return ContainerLine::None;
                }
                match paragraph_continuation(source, previous, line, &self.syntax) {
                    ParagraphContinuation::Text => {
                        self.leaf = OpenLeaf::Paragraph(line);
                        return ContainerLine::None;
                    }
                    ParagraphContinuation::Heading(..) => {
                        // Removing leading definitions can leave no heading
                        // text. The underline then starts its own block.
                        self.leaf = if can_continue(source, line, &self.syntax)
                            && self.only_definitions(source, preceding)
                        {
                            OpenLeaf::Paragraph(line)
                        } else {
                            OpenLeaf::None
                        };
                        return ContainerLine::None;
                    }
                    ParagraphContinuation::Table(..) => {
                        self.leaf = OpenLeaf::Table;
                        return ContainerLine::None;
                    }
                    ParagraphContinuation::End(_) => {}
                }
            }
            _ => {}
        }
        let matched = self.stack.len();
        while self.stack.len() < MAX_DEPTH {
            let (prefix, child) = if let Some(child) = quote(source, line, self.syntax.dialect) {
                let (_, child) = quote_body(source, child, self.syntax);
                (ContainerPrefix::Quote(self.syntax.dialect), child)
            } else if let Some(mark) = list_marker(source, line, self.syntax.dialect)
                && !mark.is_thematic(source)
            {
                (ContainerPrefix::ListItem(mark.width), mark.body)
            } else if self.syntax.extensions.footnotes
                && let Some((_, child)) = footnote_open(source, line, self.syntax.dialect)
            {
                (ContainerPrefix::Footnote, child)
            } else {
                break;
            };
            self.stack.push(prefix);
            line = child;
        }
        self.leaf = if self.stack.len() > matched
            && matches!(self.stack.last(), Some(ContainerPrefix::ListItem(_)))
            && line.blank(source)
        {
            OpenLeaf::EmptyItem
        } else {
            self.open_leaf(source, line, input)
        };
        self.definition_start = (matches!(self.leaf, OpenLeaf::Paragraph(_))
            && line.first_content_byte(source) == Some(b'['))
        .then_some((preceding.len(), line));
        if self.stack.len() > matched {
            self.reached_limit |= self.stack.len() == MAX_DEPTH;
            ContainerLine::Opened(self.levels_from(1 + matched))
        } else {
            ContainerLine::None
        }
    }

    fn only_definitions(&mut self, source: &str, preceding: &[SourceLine]) -> bool {
        let Some((start, first)) = self.definition_start.take() else {
            return false;
        };
        // Project a candidate paragraph only when its underline is reached.
        // Consecutive definitions consume disjoint prefixes of these lines.
        let lines: SourceLines = iter::once(first)
            .chain(self.project_lines(source, &preceding[start + 1..], 1 + self.stack.len()))
            .collect();
        let mut rest = &lines[..];
        while let Some((used, _)) = super::parse_definition(source, rest, &self.syntax) {
            rest = &rest[used..];
            if rest.is_empty() {
                return true;
            }
        }
        false
    }

    fn open_leaf(
        &mut self,
        source: &str,
        line: SourceLine,
        input: &mut ContainerInput<'_>,
    ) -> OpenLeaf {
        if let Some(mark) = fence_open(source, line, self.syntax.dialect) {
            return OpenLeaf::Fence(mark);
        }
        let Some(visible) = visible(source, line, self.syntax.dialect) else {
            return OpenLeaf::None;
        };
        let text = visible.content_text(source);
        // Classify MDX flow runs before considering HTML or Liquid.
        #[cfg(feature = "mdx")]
        if let Some(leaf) = self.mdx_flow(source, line, input) {
            return leaf;
        }
        if let Some(mode) = html_mode(text) {
            if mode.closes_on(source, line) {
                return OpenLeaf::None;
            }
            return OpenLeaf::Html(mode);
        }
        if matches!(text.as_bytes().first(), Some(b'{' | b'$')) {
            let Some(block) = self.delimited_block(source, visible, input, 1 + self.stack.len())
            else {
                return OpenLeaf::Paragraph(line);
            };
            let end = match block {
                DelimitedBlock::Math {
                    fence,
                    closing: None,
                } => return OpenLeaf::Math(fence),
                DelimitedBlock::Liquid { end, .. }
                | DelimitedBlock::Math {
                    closing: Some((end, _)),
                    ..
                } => end,
                // Keep the first unprefixed row outside the container even
                // when the interrupted opener falls back to a paragraph.
                DelimitedBlock::Interrupted { first_lazy } => first_lazy - 1,
            };
            return if end == input.start {
                OpenLeaf::None
            } else {
                OpenLeaf::Delimited { end, prose: false }
            };
        }
        if can_continue(source, line, &self.syntax) {
            OpenLeaf::Paragraph(line)
        } else {
            OpenLeaf::None
        }
    }

    fn delimited_block(
        &self,
        source: &str,
        first: SourceLine,
        input: &mut ContainerInput<'_>,
        matched: usize,
    ) -> Option<DelimitedBlock> {
        if first.lazy {
            return None;
        }
        let text = first.content_text(source);
        let following = self.project_lines(source, &input.lines[1..], matched);
        if text.starts_with('$') {
            return DelimitedBlock::math(source, first, input.start, following, &self.syntax);
        }
        if !self.syntax.extensions.liquid {
            return None;
        }
        let delimiter = liquid_block_delimiter(text)?;
        input.delimiters.liquid(self.prefixes(matched)).liquid(
            source,
            delimiter,
            first,
            input.start,
            following,
        )
    }

    fn prefixes(&self, matched: usize) -> impl Iterator<Item = ContainerPrefix> + Clone {
        iter::once(self.root)
            .chain(self.stack.iter().copied())
            .take(matched)
    }

    fn project_lines<'a>(
        &'a self,
        source: &'a str,
        following: &'a [SourceLine],
        matched: usize,
    ) -> impl Iterator<Item = SourceLine> + 'a {
        let prefixes = self.prefixes(matched);
        following.iter().copied().map_while(move |mut line| {
            for prefix in prefixes.clone() {
                let Some(child) = prefix.strip(source, line) else {
                    // Project potential delimiters without recursively
                    // trying to match them. The active scan owns the closer.
                    return can_continue_row(source, line, &self.syntax, |_| false)
                        .then_some(SourceLine { lazy: true, ..line });
                };
                line = child;
            }
            Some(line)
        })
    }
}
