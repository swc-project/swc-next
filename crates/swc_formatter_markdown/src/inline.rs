use std::{
    borrow::Cow,
    cell::{Cell, OnceCell},
    collections::{HashMap, HashSet},
};

use crate::document::{Block, BlockKind, Document, TableCell};
use swc_next_formatter_core::Writer;
use swc_next_markdown_parser::{
    BlockMath, Definition, Dialect, Inline, InlineExtension, InlineKind, Link, LinkTarget,
    ReferenceKind, SourceLine, Span,
    syntax::{
        alert_label, bullet_forms_thematic_break, can_continue_link_definition,
        interrupts_paragraph, is_standalone_html_tag, is_table_delimiter_row, link_suffix_fields,
        link_title_end, liquid_block_delimiter, rewrite, starts_block_math, starts_description,
        starts_footnote_definition, starts_mdx_esm,
    },
};
use swc_next_simd::{cmp::SimdPartialEq, u8x16};

use crate::{
    Formatter, ProseWrap,
    blocks::{InlinePlacement, write_inline_lines},
    link_text,
};

#[derive(Clone, Copy, Default, Eq, Ord, PartialEq, PartialOrd)]
enum Separation {
    #[default]
    None,
    Space,
    SourceLine,
    HardLine,
    ExplicitLine,
    SoftLineAfterBackslash,
    SpaceHardBreak,
}

impl Separation {
    fn trailing_spaces(self) -> &'static str {
        match self {
            Self::SoftLineAfterBackslash => " ",
            Self::SpaceHardBreak => "  ",
            _ => "",
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Word {
    before: Separation,
    start: usize,
    end: usize,
    html_only: bool,
    starts_with_text: bool,
    ends_with_text: bool,
    prefix: LinePrefix,
    keep_with_previous: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Fragment {
    Text,
    Inline,
    Html,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum LinePrefix {
    #[default]
    None,
    Escape,
    // A protected continuation can stay on its own line in Preserve mode.
    Indent,
    // Prefer joining a soft break when dedenting would open another block.
    JoinOrIndent,
}

impl Word {
    fn is_empty(self) -> bool {
        self.start == self.end
    }

    fn join(&mut self, next: Self) {
        self.end = next.end;
        self.html_only &= next.html_only;
        self.ends_with_text = next.ends_with_text;
    }

    fn text(self, buffer: &str) -> &str {
        &buffer[self.start..self.end]
    }

    fn preserve_break(&mut self, previous: &str, text: &str) {
        if setext_marker(text) {
            self.prefix = LinePrefix::Escape;
        }
        if self.before == Separation::SourceLine {
            self.before = Separation::HardLine;
        }
        protect_trailing_backslash(self, previous);
    }

    fn value(self, buffer: &str) -> Cow<'_, str> {
        let value = self.text(buffer);
        match self.prefix {
            LinePrefix::None => Cow::Borrowed(value),
            LinePrefix::Escape => Cow::Owned(format!("\\{value}")),
            LinePrefix::Indent | LinePrefix::JoinOrIndent => Cow::Owned(format!("    {value}")),
        }
    }

    fn liquid_needs_following_word(self, buffer: &str) -> bool {
        let text = self.text(buffer).trim_end();
        if !text.ends_with('}') {
            return false;
        }
        let standalone =
            |tag: &str| liquid_block_delimiter(tag).is_some_and(|end| tag.ends_with(end));
        if (self.before == Separation::None || self.before >= Separation::HardLine)
            && self.prefix == LinePrefix::None
            && standalone(text)
        {
            return true;
        }
        // A verbatim inline can itself put a Liquid opener at the start of its last line.
        text.rsplit_once(['\r', '\n']).is_some_and(|(_, line)| {
            let content = line.trim_start_matches([' ', '\t']);
            // A tab in a container can consume fewer than four columns.
            line.len() - content.len() < 4 && standalone(content)
        })
    }
}

#[derive(Default)]
pub(super) struct ProseBuffers {
    words: Vec<Word>,
    text: String,
    label: String,
}

struct Prose<'a> {
    wrap: ProseWrap,
    split_words: bool,
    alignment: &'a str,
    words: Vec<Word>,
    buffer: String,
    label_buffer: String,
    // While borrowing, word offsets refer to the document and this span
    // covers the unconsumed part of the current source line.
    remaining: Option<Span>,
    current: Word,
    reference_suffixes: Vec<ReferenceSuffix>,
    source: &'a InlineSource<'a>,
}

struct ReferenceSuffix {
    word: usize,
    marker: usize,
}

impl ReferenceSuffix {
    fn protect(&self, buffer: &str, words: &mut [Word]) {
        let suffix = &buffer[self.marker..];
        let Some((destination, title)) = link_suffix_fields(suffix) else {
            return;
        };
        let definition = suffix.starts_with(':');
        let angle = suffix[destination].starts_with('<');
        let destination_end = self.marker + destination.end;
        let fields_end = self.marker + title.unwrap_or(destination).end;
        for word in &mut words[self.word..] {
            // An angle destination cannot contain a newline.
            if angle
                && word.before == Separation::SourceLine
                && word.start > self.marker + destination.start
                && word.start < destination_end
            {
                word.before = Separation::HardLine;
            }
            // Ending the line after either field would register the definition.
            // Each separator occupies one byte in the flat buffer.
            if definition && (word.start == destination_end + 1 || word.start == fields_end + 1) {
                word.keep_with_previous = true;
            }
            if word.start > fields_end {
                break;
            }
        }
    }
}

struct InlineSource<'a> {
    document: &'a Document<'a>,
    nodes: &'a [Inline],
    lines: &'a [SourceLine],
    line_index: Cell<usize>,
    first_ticks: OnceCell<HashMap<usize, u32>>,
}

impl<'a> InlineSource<'a> {
    fn new(document: &'a Document<'a>, block: &'a Block, nodes: &'a [Inline]) -> Self {
        Self {
            document,
            nodes,
            lines: &block.lines,
            line_index: Cell::new(0),
            first_ticks: OnceCell::new(),
        }
    }

    // Edited blocks can refer to an inline group from another line.
    fn fits_source_line(&self) -> bool {
        let ([line], Some(first), Some(last)) = (self.lines, self.nodes.first(), self.nodes.last())
        else {
            return false;
        };
        line.raw.start <= first.span.start && last.span.end <= line.raw.end
    }

    // Inline nodes, including children of links and emphasis, are visited in source order.
    fn lines_at(&self, offset: u32) -> &[SourceLine] {
        let mut index = self.line_index.get();
        while self
            .lines
            .get(index)
            .is_some_and(|line| line.ending().end <= offset)
        {
            index += 1;
        }
        self.line_index.set(index);
        &self.lines[index..]
    }

    fn paragraph_break_prefix(
        &self,
        span: Span,
        separation: Separation,
        following: Option<&Inline>,
    ) -> Option<LinePrefix> {
        let [previous, next, ..] = self.lines_at(span.start) else {
            return None;
        };
        if previous.ending().end != span.end || !self.may_need_continuation_prefix(*next) {
            return None;
        }
        let source = self.document.source;
        if self.exposes_description(*next) {
            // In MDX no amount of indentation hides an explicit marker.
            return Some(match self.document.dialect() {
                Dialect::Markdown => LinePrefix::Indent,
                Dialect::Mdx => LinePrefix::Escape,
            });
        }
        // Prose after a Liquid closer keeps the node inline when dedented.
        if self.indent_protects_paragraph(1)
            && !following.is_some_and(|inline| {
                matches!(inline.kind, InlineKind::Extension(InlineExtension::Liquid))
                    && source[inline.span.end as usize..]
                        .split(['\r', '\n'])
                        .next()
                        .is_some_and(|rest| !rest.trim().is_empty())
            })
        {
            return Some(LinePrefix::JoinOrIndent);
        }
        if rewrite::normalization_opens_table(source, *previous, *next, self.document.syntax()) {
            // Soft breaks can join the delimiter to its header. An escape
            // protects a required break even if its previous line reflows.
            return Some(if separation == Separation::SourceLine {
                LinePrefix::JoinOrIndent
            } else {
                LinePrefix::Escape
            });
        }
        None
    }

    fn indent_protects_paragraph(&self, offset: usize) -> bool {
        rewrite::indent_protects_paragraph(
            self.document.source,
            self.lines,
            self.line_index.get() + offset,
            self.document.syntax(),
        )
    }

    fn may_need_continuation_prefix(&self, line: SourceLine) -> bool {
        let bytes = self.document.source.as_bytes();
        let first = bytes.get(line.content.start as usize);
        // The table markers include `:`, which also starts descriptions.
        line.virtual_spaces != 0
            || matches!(first, Some(b' ' | b'\t'))
            || is_table_delimiter_start(first)
    }

    // Only a single line of JSX-led prose may reflow in Preserve mode.
    // A required break or an ordinary continuation rules that out before
    // splitting any words. Leave multiline inline nodes to their own layout.
    fn may_join_lines(&self) -> bool {
        let mut nodes = self.nodes.iter();
        for [line, next] in self.lines.array_windows() {
            let Some(node) = nodes.find(|node| node.span.end > line.raw.end) else {
                return true;
            };
            if node.span.end != line.ending().end {
                return true;
            }
            match node.kind {
                InlineKind::HardBreak => return false,
                InlineKind::SoftBreak => {
                    let text = self.document.text(next.content);
                    if !self.may_need_continuation_prefix(*next)
                        && !text.starts_with('>')
                        && !starts_with_list_marker(text)
                    {
                        return false;
                    }
                }
                _ => return true,
            }
        }
        true
    }

    fn exposes_description(&self, line: SourceLine) -> bool {
        let source = self.document.source;
        let syntax = self.document.syntax();
        syntax.extensions.description_lists
            && (line.lazy || syntax.dialect == Dialect::Markdown && line.indent(source) >= 4)
            && line.has_description_marker(source)
    }

    // Restoring an omitted container prefix makes a lazy row explicit.
    // Moving a tab to a different column can also expose a block marker.
    fn literal_needs_indent(&self, offset: usize, column: usize) -> bool {
        let source = self.document.source;
        let index = self.line_index.get() + offset;
        let line = self.lines[index];
        if self.document.dialect() == Dialect::Markdown
            && line.with_column(column).indent(source) >= 4
        {
            return false;
        }
        line.lazy && setext_marker(self.document.text(line.content).trim_matches([' ', '\t']))
            || self.indent_protects_paragraph(offset)
            || rewrite::normalization_opens_table(
                source,
                self.lines[index - 1],
                line,
                self.document.syntax(),
            )
            || self.exposes_description(line)
    }

    fn lines_if_multiline(&self, span: Span) -> Option<&[SourceLine]> {
        let lines = self.lines_at(span.start);
        (span.end > lines.first()?.raw.end).then_some(lines)
    }

    fn multiline_literal(
        &self,
        node: &Inline,
        lines: &[SourceLine],
        column: usize,
    ) -> Option<String> {
        let span = node.span;
        let mut text = String::with_capacity((span.end - span.start) as usize);
        for (i, &line) in lines
            .iter()
            .enumerate()
            .take_while(|(_, line)| line.raw.start < span.end)
        {
            let Some(fragment) = line.clipped(span) else {
                continue;
            };
            // Supplying a missing container prefix turns a lazy continuation
            // into an ordinary paragraph line, whose indentation is stripped.
            if i != 0
                && line.lazy
                && matches!(node.kind, InlineKind::CodeSpan(_))
                && self.document.dialect() == Dialect::Markdown
                && line.indent(self.document.source) != 0
            {
                return None;
            }
            if i != 0 && self.literal_needs_indent(i, column) {
                // Code spans can keep indentation as data on lazy or MDX
                // lines. Use the decoded value before adding new indentation.
                if matches!(node.kind, InlineKind::CodeSpan(_)) {
                    return None;
                }
                text.push_str("    ");
                text.push_str(
                    self.document
                        .text(fragment.content)
                        .trim_start_matches([' ', '\t']),
                );
            } else {
                fragment.append(self.document.source, &mut text);
            }
            if !fragment.ending().is_empty() {
                text.push('\n');
            }
        }
        Some(text)
    }

    // A shorter code delimiter can pair with an earlier literal run, even across a link label.
    // Index first occurrences only when a code span would actually be shortened.
    fn literal_tick_precedes(&self, width: usize, offset: u32) -> bool {
        let first = self.first_ticks.get_or_init(|| {
            let mut first = HashMap::new();
            Self::collect_ticks(self.document, self.nodes, &mut first);
            first
        });
        first.get(&width).is_some_and(|&start| start < offset)
    }

    fn collect_ticks(document: &Document<'_>, nodes: &[Inline], first: &mut HashMap<usize, u32>) {
        for node in nodes {
            match &node.kind {
                InlineKind::Text => {
                    let mut text = document.text(node.span);
                    while let Some(start) = text.find('`') {
                        let run = &text[start..];
                        text = run.trim_start_matches('`');
                        first
                            .entry(run.len() - text.len())
                            .or_insert(node.span.start);
                    }
                }
                InlineKind::Emphasis(children)
                | InlineKind::Strong(children)
                | InlineKind::Delete(children) => {
                    Self::collect_ticks(document, document.inlines(*children), first);
                }
                InlineKind::Link(link) | InlineKind::Image(link) => Self::collect_ticks(
                    document,
                    document.inlines(document.link(*link).children),
                    first,
                ),
                _ => {}
            }
        }
    }
}

mod emphasis;
use emphasis::{Emphasis, EmphasisScope};

impl<'a> Prose<'a> {
    fn new(
        source: &'a InlineSource<'a>,
        wrap: ProseWrap,
        alignment: &'a str,
        mut buffers: ProseBuffers,
    ) -> Self {
        buffers.words.clear();
        buffers.text.clear();
        Self {
            wrap,
            split_words: wrap != ProseWrap::Preserve,
            alignment,
            words: buffers.words,
            buffer: buffers.text,
            label_buffer: buffers.label,
            remaining: None,
            current: Word::default(),
            reference_suffixes: Vec::new(),
            source,
        }
    }

    fn reserve_text(&mut self) {
        let nodes = self.source.nodes;
        if let (Some(first), Some(last)) = (nodes.first(), nodes.last()) {
            self.buffer
                .reserve(last.span.end.saturating_sub(first.span.start) as usize);
        }
    }

    fn borrow_line(&mut self, line: Span, before: Separation) {
        let start = line.start as usize;
        self.remaining = Some(line);
        self.current = Word {
            before,
            start,
            end: start,
            ..Word::default()
        };
    }

    // Move the borrowed prefix once when formatting changes a fragment or
    // the paragraph needs reflow. A completed boundary occupies one space.
    #[cold]
    fn materialize(&mut self) {
        let Some(line) = self.remaining.take() else {
            return;
        };
        self.reserve_text();
        let source = self.source.document.source;
        for word in &mut self.words {
            let text = word.text(source);
            word.start = self.buffer.len();
            self.buffer.push_str(text);
            word.end = self.buffer.len();
            self.buffer.push(' ');
        }
        let start = self.buffer.len();
        self.buffer
            .push_str(&source[self.current.start..line.start as usize]);
        self.current.end = start + (self.current.end - self.current.start);
        self.current.start = start;
    }

    fn current_text(&self) -> &str {
        match self.remaining {
            Some(line) => &self.source.document.source[self.current.start..line.start as usize],
            None => &self.buffer[self.current.start..],
        }
    }

    // A matching span proves that the source bytes already occupy this
    // part of the line. Other spans still go through the spelling check.
    #[inline]
    fn extend_span(&mut self, span: Span) -> bool {
        if let Some(line) = &mut self.remaining
            && line.start == span.start
            && span.end <= line.end
            && !span.is_empty()
        {
            line.start = span.end;
            self.current.end = span.end as usize;
            return true;
        }
        false
    }

    #[inline]
    fn extend_source(&mut self, text: &str) -> bool {
        let Some(line) = &mut self.remaining else {
            return false;
        };
        let start = line.start as usize;
        let end = start + text.len();
        if end <= line.end as usize {
            let next = &self.source.document.source.as_bytes()[start..end];
            if next.as_ptr() == text.as_ptr() || next == text.as_bytes() {
                line.start = end as u32;
                self.current.end = end;
                return true;
            }
        }
        self.materialize();
        false
    }

    #[inline(always)]
    fn append(&mut self, text: &str, fragment: Fragment) {
        if text.is_empty() {
            return;
        }
        if self.split_words {
            let first = self.current.is_empty();
            if first {
                self.current.starts_with_text = fragment == Fragment::Text;
            }
            self.current.ends_with_text = fragment == Fragment::Text;
            self.current.html_only =
                fragment == Fragment::Html && (first || self.current.html_only);
        } else if self.extend_source(text) {
            return;
        }
        self.buffer.push_str(text);
        self.current.end = self.buffer.len();
    }

    fn groups_spaces(&self, first: Option<&u8>, html_only: bool) -> bool {
        match self.wrap {
            ProseWrap::Preserve => !self.split_words,
            // Punctuation-led words and HTML can affect the following source
            // line. A plain text run can keep its interior spaces together.
            ProseWrap::Never => !html_only && !first.is_some_and(u8::is_ascii_punctuation),
            ProseWrap::Always => false,
        }
    }

    #[inline(always)]
    fn atom(&mut self, text: &str) {
        self.append(text, Fragment::Inline);
    }

    fn source_atom(&mut self, span: Span) {
        if !self.extend_span(span) {
            self.atom(self.source.document.text(span));
        }
    }

    // An unchecked task needs a single space. Keep the spelling of an
    // unrecognized prefix together while allowing the body to reflow.
    fn literal_task_prefix<'n>(&mut self, nodes: &'n [Inline]) -> &'n [Inline] {
        let [
            Inline {
                kind: InlineKind::Text,
                span,
            },
            rest @ ..,
        ] = nodes
        else {
            return nodes;
        };
        let text = self.source.document.text(*span);
        let Some(inner) = text.strip_prefix('[') else {
            return nodes;
        };
        let tail = inner.trim_start_matches([' ', '\t']);
        if tail.len() < inner.len() && tail.starts_with(']') {
            let end = span.end - tail.len() as u32 + 1;
            self.source_atom((span.start..end).into());
            self.source_text((end..span.end).into());
            return rest;
        }
        if tail.is_empty()
            && let [
                Inline {
                    kind: InlineKind::SoftBreak,
                    ..
                },
                right,
                ..,
            ] = rest
            && self.source.document.text(right.span).starts_with(']')
        {
            self.source_text(*span);
            self.separate(Separation::HardLine);
            return &rest[1..];
        }
        nodes
    }

    fn reference_suffix_can_reflow(&self, block: &Block, node: &Inline, link: &Link) -> bool {
        let LinkTarget::Reference { kind, .. } = link.target else {
            return false;
        };
        let multiline = block.lines.len() > 1;
        if self.wrap != ProseWrap::Always && !multiline {
            return false;
        }
        let suffix = self.source.document.text(node.span.end..block.span().end);
        match suffix.as_bytes().first() {
            Some(b':') => {
                self.words.is_empty()
                    && self.current.is_empty()
                    && kind == ReferenceKind::Shortcut
                    && matches!(node.kind, InlineKind::Link(_))
            }
            Some(b'(') => {
                multiline
                    && suffix[1..]
                        .trim_start_matches([' ', '\t'])
                        .starts_with(['<', '\r', '\n'])
            }
            _ => false,
        }
    }

    #[inline(always)]
    fn source_text(&mut self, span: Span) {
        if self.split_words {
            return self.reflow_text(self.source.document.text(span));
        }
        let source = self.source.document.source.as_bytes();
        let bytes = &source[span.start as usize..span.end as usize];
        match text_spacing(bytes) {
            TextSpacing::Irregular(offset) => self.normalize_preserved(span, offset),
            _ => self.preserve_run(span),
        }
    }

    // The spacing scan has already located the first separator to normalize.
    fn normalize_preserved(&mut self, mut span: Span, mut offset: usize) {
        let source = self.source.document.source.as_bytes();
        loop {
            let stop = span.start + offset as u32;
            self.preserve_run((span.start..stop).into());
            self.separate(match source[stop as usize] {
                b'\r' | b'\n' => Separation::SourceLine,
                _ => Separation::Space,
            });
            span.start = stop + 1;
            while span.start < span.end && matches!(source[span.start as usize], b' ' | b'\t') {
                span.start += 1;
            }
            let remaining = &source[span.start as usize..span.end as usize];
            let TextSpacing::Irregular(next) = text_spacing(remaining) else {
                break;
            };
            offset = next;
        }
        self.preserve_run(span);
    }

    #[inline(always)]
    fn preserve_run(&mut self, mut span: Span) {
        if span.is_empty() {
            return;
        }
        let document = self.source.document;
        let source = document.source.as_bytes();
        // A pending separator supplies the leading space.
        let written = self
            .remaining
            .map_or(self.buffer.len(), |line| line.start as usize);
        if (self.current.is_empty() || self.current.end < written)
            && source[span.start as usize] == b' '
        {
            span.start += 1;
            if span.is_empty() {
                return;
            }
        }
        if !self.extend_span(span) {
            self.append(document.text(span), Fragment::Text);
        }
        // Keep a trailing space pending until the next fragment joins it.
        self.current.end -= usize::from(source[span.end as usize - 1] == b' ');
    }

    fn reflow_text(&mut self, text: &str) {
        let body = text.strip_prefix(' ').unwrap_or(text);
        let body = body.strip_suffix(' ').unwrap_or(body);
        let split_words = match text_spacing(body.as_bytes()) {
            TextSpacing::Unbroken => false,
            TextSpacing::Spaced if !body.starts_with(' ') && !body.ends_with(' ') => {
                !self.groups_spaces(body.as_bytes().first(), false)
            }
            // An outside space adjacent to a space in the body also needs normalization.
            _ => return self.normalize_reflow(text),
        };
        if text.starts_with(' ') {
            self.separate(Separation::Space);
        }
        let start = self.buffer.len();
        self.append(body, Fragment::Text);
        if split_words {
            // The normalized bytes already contain the separators. Record
            // the words in that range without copying each one separately.
            for offset in memchr::memchr_iter(b' ', body.as_bytes()) {
                let end = start + offset;
                self.words.push(Word {
                    end,
                    ..self.current
                });
                self.current = Word {
                    before: Separation::Space,
                    start: end + 1,
                    end: self.buffer.len(),
                    starts_with_text: true,
                    ends_with_text: true,
                    ..Word::default()
                };
            }
        }
        if text.ends_with(' ') {
            self.separate(Separation::Space);
        }
    }

    fn normalize_reflow(&mut self, text: &str) {
        let bytes = text.as_bytes();
        let mut start = 0;
        for (index, &byte) in bytes.iter().enumerate() {
            let separator = match byte {
                b' ' | b'\t' => Separation::Space,
                b'\r' | b'\n' => Separation::SourceLine,
                _ => continue,
            };
            self.append(&text[start..index], Fragment::Text);
            self.separate(separator);
            start = index + 1;
        }
        self.append(&text[start..], Fragment::Text);
    }

    fn separate(&mut self, separator: Separation) {
        if self.current.is_empty() {
            if !self.words.is_empty() {
                self.current.before = self.current.before.max(separator);
            }
            return;
        }
        if self.remaining.is_some() {
            if separator != Separation::Space
                && let Some(next) = self.source.lines.get(self.words.len() + 1)
            {
                self.words.push(self.current);
                self.borrow_line(next.content, separator);
                return;
            }
            self.materialize();
        }
        if self.current.end == self.buffer.len() {
            self.buffer.push(' ');
        }
        if separator == Separation::Space
            && self.groups_spaces(
                self.buffer.as_bytes().get(self.current.start),
                self.current.html_only,
            )
        {
            return;
        }
        self.words.push(self.current);
        self.current = Word {
            before: separator,
            start: self.buffer.len(),
            end: self.buffer.len(),
            ..Word::default()
        };
    }

    fn starts_table_delimiter(&self, index: usize, text: &str) -> bool {
        if !self.source.document.syntax().extensions.tables {
            return false;
        }
        match text.as_bytes().first() {
            Some(b'|') if text.len() == 1 => {
                // Padding after the opening pipe puts the first cell in the next word.
                self.words.get(index + 1).is_some_and(|next| {
                    let cell = next.text(&self.buffer);
                    next.before < Separation::HardLine
                        && cell.starts_with([':', '-'])
                        && is_table_delimiter_row(cell)
                })
            }
            first if is_table_delimiter_start(first) => is_table_delimiter_row(text),
            _ => false,
        }
    }

    fn requires_prefix_word(&self, index: usize, word: &str) -> bool {
        if word.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) {
            return false;
        }
        if self.starts_table_delimiter(index, word) {
            return true;
        }
        let syntax = self.source.document.syntax();
        match word.as_bytes().first() {
            Some(b'<') => rewrite::html_interrupts_after_reflow(
                word.split(['\r', '\n']).next().unwrap_or(word),
            ),
            Some(b'>') => true,
            Some(b'[') => syntax.extensions.footnotes && starts_footnote_definition(word),
            Some(b':') => syntax.extensions.description_lists && word == ":",
            Some(b'$') => starts_block_math(word, syntax.extensions.block_math),
            Some(b'{') => {
                let first_line = word.split(['\r', '\n']).next().unwrap_or(word);
                syntax.extensions.liquid && liquid_block_delimiter(first_line).is_some()
            }
            Some(b'#') => word.len() <= 6 && word.bytes().all(|byte| byte == b'#'),
            Some(b'+') => word.len() == 1,
            Some(b'`') => word.starts_with("```"),
            Some(b'~') => word.starts_with("~~~"),
            Some(b'=' | b'-' | b'*' | b'_') => word
                .bytes()
                .all(|byte| matches!(byte, b'=' | b'-' | b'*' | b'_')),
            Some(b'0'..=b'9') => ordered_marker(word).is_some(),
            _ => false,
        }
    }

    // After a required break, attach the delimiter to the first word that rules out
    // a table. If the whole source line is a delimiter, its first marker needs escaping.
    fn anchor_table_delimiter(&self, index: usize) -> (usize, LinePrefix) {
        let mut end = index;
        for word in &self.words[index + 1..] {
            if word.before != Separation::Space {
                break;
            }
            end += 1;
            let text = word.text(&self.buffer);
            if text != "|" && !is_table_delimiter_row(text) {
                return (end, LinePrefix::None);
            }
        }
        let row = &self.buffer[self.words[index].start..self.words[end].end];
        if is_table_delimiter_row(row) {
            // Once escaped, the row can wrap like the same literal text on reparse.
            (index, LinePrefix::Escape)
        } else {
            (end, LinePrefix::None)
        }
    }

    // A breakable space may stay flat. A two-space hard break also places
    // an ASCII space after the first word, unlike an ordinary line ending.
    fn opening_text(&self) -> &str {
        match self.words.as_slice() {
            [first, next, ..]
                if matches!(next.before, Separation::Space | Separation::SpaceHardBreak) =>
            {
                &self.buffer[first.start..next.start]
            }
            [first, ..] => first.text(&self.buffer),
            [] => "",
        }
    }

    fn write_definition_prefix(&self, blank: bool, writer: &mut Writer<'_>) {
        let Some(first) = self.words.first() else {
            return;
        };
        let line = first
            .text(&self.buffer)
            .split(['\r', '\n'])
            .next()
            .unwrap_or_default();
        let syntax = self.source.document.syntax();
        if interrupts_paragraph(line, syntax) {
            writer.text("    ");
            return;
        }
        // A fresh paragraph may open a description list. Check the lines
        // that survived reflow, so a second pass chooses the same separator.
        let description = syntax.extensions.description_lists
            && self.words[1..].iter().any(|word| {
                word.before >= Separation::SourceLine
                    && word.prefix == LinePrefix::None
                    && starts_description(word.text(&self.buffer))
            });
        if blank && !starts_with_list_marker(line) && !description {
            writer.hard_line();
            return;
        }
        // Restoring a lazy list prefix can turn the definition into a GFM
        // table header. Keep its attached paragraph outside the table grammar.
        if self.starts_table_delimiter(0, line) && line.contains(['|', ':']) {
            writer.text(match syntax.dialect {
                Dialect::Markdown => "    ",
                Dialect::Mdx => "\\",
            });
        }
    }

    fn into_buffers(self) -> ProseBuffers {
        ProseBuffers {
            words: self.words,
            text: self.buffer,
            label: self.label_buffer,
        }
    }

    fn into_text(mut self) -> String {
        // A single run has no boundary to reflow. Keep it out of the word vector.
        let words = if self.words.is_empty() && !self.current.is_empty() {
            std::slice::from_ref(&self.current)
        } else {
            self.finish(InlinePlacement::Body, false, false);
            self.words.as_slice()
        };
        if let [word] = words
            && word.start == 0
            && word.prefix == LinePrefix::None
        {
            self.buffer.truncate(word.end);
            return self.buffer;
        }
        let mut result = String::with_capacity(self.buffer.len());
        for part in words {
            match part.before {
                Separation::None => {}
                Separation::Space => result.push(' '),
                _ => {
                    result.push_str(part.before.trailing_spaces());
                    result.push('\n');
                    result.push_str(self.alignment);
                }
            }
            result.push_str(&part.value(&self.buffer));
        }
        result
    }

    #[inline]
    fn joins_line(&self, previous: Word, word: Word, join_markers: bool) -> bool {
        if word.before != Separation::SourceLine {
            return false;
        }
        let text = word.text(&self.buffer);
        // Preserve groups a whole line, including the text after its first word.
        if join_markers && starts_with_list_marker(text) {
            return !ends_in_cjk(previous.text(&self.buffer));
        }
        word.prefix == LinePrefix::JoinOrIndent
            || self.wrap != ProseWrap::Preserve && word.prefix == LinePrefix::Indent
            || text.starts_with('>')
    }

    // A JSX-led paragraph uses fill only when normalization leaves a single
    // line. At this point we still have every word and every source boundary.
    fn resolve_wrap(&mut self, flat: bool, join_markers: bool) {
        let single_line = flat
            && self.words.array_windows().all(|&[left, right]| {
                right.before == Separation::Space
                    || self.joins_line(left, right, join_markers)
                        && !setext_marker(right.text(&self.buffer))
            });
        if single_line {
            self.wrap = ProseWrap::Always;
        } else {
            // Restore the line groups normally collected in Preserve mode.
            self.words.dedup_by(|word, previous| {
                if word.before != Separation::Space {
                    return false;
                }
                previous.join(*word);
                true
            });
        }
    }

    // Only source breaks can change a line prefix. Return the last word
    // that must stay with a newly protected opener, if there is one.
    fn resolve_source_break(
        &mut self,
        index: usize,
        previous: Word,
        word: &mut Word,
        join_markers: bool,
    ) -> Option<usize> {
        let wrap = self.wrap;
        let syntax = self.source.document.syntax();
        let value = word.text(&self.buffer);
        let left = previous.text(&self.buffer);
        let setext = setext_marker(value)
            && self
                .words
                .get(index + 1)
                .is_none_or(|next| next.before >= Separation::SourceLine);
        if !setext
            && self.joins_line(previous, *word, join_markers)
            && (wrap != ProseWrap::Preserve
                || can_reflow_before_next_line(
                    left,
                    value,
                    &mut self.words[index + 1..],
                    &self.buffer,
                    syntax.extensions.tables,
                ))
        {
            word.before = Separation::Space;
            word.prefix = LinePrefix::None;
            return None;
        }
        if word.before == Separation::SourceLine {
            if wrap != ProseWrap::Preserve
                && !(previous.html_only && word.html_only)
                && !has_ambiguous_cjk_boundary(left, value)
            {
                word.before = Separation::Space;
                return None;
            }
            word.before = Separation::HardLine;
        }
        if setext {
            word.prefix = LinePrefix::Escape;
            return None;
        }
        match word.prefix {
            LinePrefix::Escape => None,
            LinePrefix::Indent | LinePrefix::JoinOrIndent => {
                // The indentation protects an opener such as "1. item".
                // Breaking after the marker can make it redundant on reparse.
                if wrap == ProseWrap::Preserve {
                    // Appending text can also make a protected line ordinary prose.
                    keep_source_break(&mut self.words[index + 1..]);
                }
                Some(index + 1)
            }
            LinePrefix::None
                if wrap == ProseWrap::Always && self.starts_table_delimiter(index, value) =>
            {
                let (end, prefix) = self.anchor_table_delimiter(index);
                word.prefix = prefix;
                Some(end)
            }
            LinePrefix::None => Some(
                index
                    + protect_line_start(
                        value,
                        &mut self.words[index + 1..],
                        &self.buffer,
                        wrap,
                        syntax.extensions.block_math,
                        false,
                        None,
                    ),
            ),
        }
    }

    fn finish(&mut self, placement: InlinePlacement<'_>, join_markers: bool, flat: bool) {
        if !self.current.is_empty() {
            self.words.push(self.current);
        }
        // Line-start protection and joining both act on a boundary between words.
        if self.words.len() < 2 {
            return;
        }
        // Without a blank separator the first line terminates the table.
        // Joining another word to it may turn it into a body row. The rest
        // of the paragraph can still reflow normally.
        if matches!(placement, InlinePlacement::AfterTable(_)) {
            keep_source_break(&mut self.words[1..]);
        }
        if self.wrap == ProseWrap::Preserve
            && !self.split_words
            && self.finish_preserved_lines(join_markers)
        {
            return;
        }
        for suffix in &self.reference_suffixes {
            suffix.protect(&self.buffer, &mut self.words);
        }
        if self.wrap == ProseWrap::Preserve && self.split_words {
            self.resolve_wrap(flat, join_markers);
        }
        let wrap = self.wrap;
        // Check the paragraph once before trimming or scanning individual
        // words for standalone Liquid tags or math blocks.
        let syntax = self.source.document.syntax();
        let may_have_liquid =
            wrap == ProseWrap::Always && syntax.extensions.liquid && self.buffer.contains('}');
        let block_math = syntax.extensions.block_math;
        let may_have_math = wrap == ProseWrap::Always
            && block_math == BlockMath::Fenced
            && self.buffer.contains('$');
        let mut count = 1;
        // A group can grow as words join. Inspect only its last original word for Liquid.
        let mut previous_word = self.words[0];
        let first = previous_word.text(&self.buffer);
        // GitHub consumes a standalone marker on the first quote line even
        // when the formatter parses the rest as ordinary Markdown prose.
        if matches!(placement, InlinePlacement::QuoteStart)
            && self.words[1].before == Separation::SourceLine
            && alert_label(first).is_some_and(|label| first.len() == label.len() + 3)
        {
            self.words[1].before = Separation::HardLine;
        }
        let mut join_through = protect_line_start(
            first,
            &mut self.words[1..],
            &self.buffer,
            wrap,
            block_math,
            true,
            placement.bullet(),
        );
        // A title can span lines, but must end the line. Keep the next
        // word on the same line as its closer, even in a tight list item.
        if matches!(
            placement,
            InlinePlacement::AfterDefinition { blank: false, .. }
        ) && wrap == ProseWrap::Always
            && let Some(end) = link_title_end(&self.buffer)
            && let Some(next) = self.words.iter_mut().find(|word| word.start == end + 1)
        {
            next.keep_with_previous = true;
        }
        if matches!(placement, InlinePlacement::AfterDefinition { .. })
            && self.words[1].before == Separation::Space
            && list_marker_can_interrupt(first) == Some(true)
        {
            // Keep the body with its marker so its paragraph indentation remains necessary after wrapping.
            join_through = join_through.max(1);
        }
        for index in 1..self.words.len() {
            let mut word = self.words[index];
            let previous_group = self.words[count - 1];
            if word.before >= Separation::SourceLine
                && let Some(end) =
                    self.resolve_source_break(index, previous_group, &mut word, join_markers)
            {
                join_through = end;
            }
            let left = previous_group.text(&self.buffer);
            let value = word.text(&self.buffer);
            // An inline span can itself contain the physical line break
            // before a potential math opener. Keep its disambiguating dollar.
            if may_have_math
                && let Some((_, tail)) = previous_word.text(&self.buffer).rsplit_once(['\r', '\n'])
                && starts_block_math(tail, block_math)
            {
                let through = words_through_delimiter(&self.words[index..], &self.buffer, '$');
                join_through = join_through.max(index - 1 + through);
            }
            if word.before == Separation::Space
                && (word.keep_with_previous
                    // An isolated MDX tag or expression becomes a flow block.
                    || (word.html_only || previous_group.html_only)
                        && self.source.document.dialect() == Dialect::Mdx
                    || wrap != ProseWrap::Always
                    || index <= join_through
                    || previous_group.ends_with_text && word.starts_with_text && has_ambiguous_cjk_boundary(left, value)
                    || ends_with_unescaped_backslash(left)
                    || may_have_liquid && previous_word.liquid_needs_following_word(&self.buffer)
                    // A joined line can begin with a normalized code span
                    // that no longer looks like the source fence.
                    || self.requires_prefix_word(index, value))
            {
                self.words[count - 1].join(word);
            } else {
                protect_trailing_backslash(&mut word, left);
                self.words[count] = word;
                count += 1;
            }
            previous_word = word;
        }
        self.words.truncate(count);
    }

    // Preserve already groups ordinary spaces. Resolve each break on a copy so
    // a later join can still reflow the original words.
    fn try_write_preserved_lines<'doc>(&self, text: &'doc str, writer: &mut Writer<'doc>) -> bool {
        // The last line is still in current. A single line needs no lookahead.
        if self.current.is_empty() || self.current.prefix != LinePrefix::None {
            return false;
        }
        let Some((first, rest)) = self.words.split_first() else {
            writer.text(self.current.text(text));
            return true;
        };
        if first.prefix != LinePrefix::None {
            return false;
        }
        let first = first.text(text);
        let mut previous = first;
        let remaining = rest.iter().copied().chain([self.current]);
        let lines = remaining.map(move |mut word| {
            let line = word.text(text);
            // Leave possible joins to finish, which knows the paragraph context.
            if word.before == Separation::SourceLine
                && (word.prefix == LinePrefix::JoinOrIndent
                    || line.starts_with('>')
                    || starts_with_list_marker(line))
            {
                return None;
            }
            word.preserve_break(previous, line);
            previous = line;
            (word.prefix == LinePrefix::None).then_some((word.before, line))
        });
        writer.try_write_sequence(
            lines,
            3, // Trailing spaces, line break and text.
            |writer| writer.text(first),
            |writer, (before, line)| {
                writer.text(before.trailing_spaces());
                write_separator(writer, before);
                writer.text(line);
            },
        )
    }

    fn finish_preserved_lines(&mut self, join_markers: bool) -> bool {
        let mut previous = self.words[0];
        if self
            .words
            .array_windows()
            .any(|&[left, right]| self.joins_line(left, right, join_markers))
        {
            return false;
        }
        for next in &mut self.words[1..] {
            next.preserve_break(previous.text(&self.buffer), next.text(&self.buffer));
            previous = *next;
        }
        true
    }
}

impl<'a> Formatter<'a, '_, '_> {
    #[inline]
    pub(super) fn inlines(
        &mut self,
        block: &Block,
        nodes: &[Inline],
        wrap: ProseWrap,
        placement: InlinePlacement<'_>,
        writer: &mut Writer<'a>,
    ) {
        if !self.html.is_empty()
            && matches!(block.kind, BlockKind::Paragraph(_))
            && let Some(raw) = self.html.overlap(block.span())
        {
            // A physical blank ends the paragraph as well as the HTML.
            // Split only at a top-level break, never inside an inline node.
            let before = nodes.partition_point(|node| node.span.end <= raw.span.start);
            let end = nodes[..before].iter().rposition(|node| {
                matches!(node.kind, InlineKind::SoftBreak | InlineKind::HardBreak)
            });
            let start = if let Some(end) = end {
                self.prose(block, &nodes[..end], wrap, placement, writer);
                nodes[end].span.start
            } else {
                block.span().start
            };
            writer.literal_text(self.text(start..block.span().end));
        } else {
            self.prose(block, nodes, wrap, placement, writer);
        }
    }

    fn prose(
        &mut self,
        block: &Block,
        nodes: &[Inline],
        wrap: ProseWrap,
        placement: InlinePlacement<'_>,
        writer: &mut Writer<'a>,
    ) {
        let at_document_start = matches!(placement, InlinePlacement::DocumentStart);
        if let Some(bullet) = placement.bullet()
            && let Some(line) = block.lines.first()
            && bullet_forms_thematic_break(bullet, self.text(line.content).as_bytes())
        {
            writer.text("\\");
        }
        // MDX ESM can open a block at column one, but never interrupts prose.
        // A container or an ATX marker already keeps the text off that margin.
        let mdx_margin = self.document.dialect() == Dialect::Mdx
            && self.prefix_columns == 0
            && !matches!(&block.kind, BlockKind::Heading(heading) if heading.opening().is_some());
        if !matches!(placement, InlinePlacement::AfterDefinition { .. })
            && wrap != ProseWrap::Always
            && let Some(text) = self.source_inline_line(block, nodes)
        {
            if mdx_margin && starts_mdx_esm(text) {
                writer.space();
            } else if at_document_start {
                self.preserve_prose_start(block, text, false, writer);
            }
            writer.text(text);
            return;
        }
        let source = InlineSource::new(self.document, block, nodes);
        let jsx =
            |node: &Inline| matches!(node.kind, InlineKind::Extension(InlineExtension::MdxJsx));
        // Keep a line enclosed by JSX together so wrapping cannot
        // introduce new text children or change an inline tag to flow.
        let leading_jsx = wrap == ProseWrap::Preserve
            && self.document.dialect() == Dialect::Mdx
            && nodes.first().is_some_and(jsx)
            && !nodes.last().is_some_and(jsx);
        let wrap = match wrap {
            ProseWrap::Preserve if leading_jsx && block.lines.len() == 1 => ProseWrap::Always,
            // A single line has no soft breaks to join. Preserve can borrow
            // its text without splitting the line into words first.
            ProseWrap::Never if source.fits_source_line() => ProseWrap::Preserve,
            // Reflow can join a literal opening to a closing pair on a
            // different line and turn ordinary text into a wiki link.
            ProseWrap::Never | ProseWrap::Always
                if self.document.syntax().extensions.wiki_links
                    && self.text(block.span()).contains("]]")
                    && self.has_literal_wiki_opening(nodes) =>
            {
                ProseWrap::Preserve
            }
            _ => wrap,
        };
        let mut prose = Prose::new(
            &source,
            wrap,
            placement.hanging_indent(),
            std::mem::take(&mut self.prose_buffers),
        );
        // Only paragraph layout sees both sides of every line. Link labels
        // and the wiki-link fallback must retain their own source breaks.
        let join_markers = wrap == ProseWrap::Preserve
            && self.prose_wrap == ProseWrap::Preserve
            && matches!(block.kind, BlockKind::Paragraph(_));
        // Collect words for a possible single line without reflowing literals or labels.
        prose.split_words |= leading_jsx && join_markers && source.may_join_lines();
        if !prose.split_words
            && matches!(
                placement,
                InlinePlacement::Body
                    | InlinePlacement::QuoteStart
                    | InlinePlacement::Hanging(_)
                    | InlinePlacement::ListItem(_)
            )
            && let Some(line) = block.lines.first()
        {
            prose.borrow_line(line.content, Separation::None);
        } else {
            prose.reserve_text();
        }
        let emphasis = EmphasisScope::new(&source, nodes);
        let nodes = if matches!(placement, InlinePlacement::ListItem(_))
            && self.document.syntax().extensions.task_lists
            && matches!(block.kind, BlockKind::Paragraph(_))
        {
            prose.literal_task_prefix(nodes)
        } else {
            nodes
        };
        self.collect_inlines(
            block,
            nodes,
            Separation::SourceLine,
            emphasis.context(),
            &mut prose,
        );
        if prose.remaining.is_some() {
            if prose.try_write_preserved_lines(self.document.source, writer) {
                self.prose_buffers = prose.into_buffers();
                return;
            }
            prose.materialize();
        }
        // All words share the same text buffer. Borrow their slices from a single
        // arena copy when there are no literal newlines to expand.
        let flat_text = memchr::memchr2(b'\r', b'\n', prose.buffer.as_bytes())
            .is_none()
            .then(|| self.context.allocator().alloc_str(&prose.buffer));
        prose.finish(placement, join_markers, flat_text.is_some());
        if let InlinePlacement::AfterDefinition { blank, .. } = placement {
            prose.write_definition_prefix(blank, writer);
        }
        if mdx_margin && starts_mdx_esm(prose.opening_text()) {
            writer.space();
        } else if at_document_start
            && let Some(first) = prose.words.first()
            && first.prefix == LinePrefix::None
        {
            self.preserve_prose_start(
                block,
                first.text(&prose.buffer),
                prose.words.len() > 1,
                writer,
            );
        }
        let write_word = |part: &Word, writer: &mut Writer<'a>| match flat_text {
            Some(text) if part.prefix == LinePrefix::None => writer.text(part.text(text)),
            Some(text) => writer.text(part.value(text)),
            None => write_inline_lines(writer, &part.value(&prose.buffer), prose.alignment),
        };
        if prose.wrap == ProseWrap::Always && prose.words.len() > 1 {
            writer.fill(|writer| {
                let mut parts = prose.words.iter();
                while let Some(part) = parts.next() {
                    if part.before != Separation::None {
                        writer.fill_entry(|writer| write_separator(writer, part.before));
                    }
                    writer.fill_entry(|writer| {
                        write_word(part, writer);
                        // Measure the marker with this word, but keep the break
                        // in its own separator so the next word starts a new fit.
                        if let Some(next) = parts.as_slice().first() {
                            writer.text(next.before.trailing_spaces());
                        }
                    });
                }
            });
        } else {
            for part in &prose.words {
                writer.text(part.before.trailing_spaces());
                write_separator(writer, part.before);
                write_word(part, writer);
            }
        }
        self.prose_buffers = prose.into_buffers();
    }

    fn has_literal_wiki_opening(&self, nodes: &[Inline]) -> bool {
        nodes.iter().any(|node| {
            let is_opening = || {
                let text = self.text(node.span);
                text.contains("[[")
                    || text.ends_with('[') && self.document.source[node.span.end as usize..].starts_with('[')
            };
            match &node.kind {
                InlineKind::Text => is_opening(),
                InlineKind::Link(id) => {
                    let link = self.document.link(*id);
                    matches!(&link.target, LinkTarget::Reference { identifier, .. }
                        if self.document.reference_definition(*identifier).is_none() && is_opening())
                        || self.has_literal_wiki_opening(self.document.inlines(link.children))
                }
                InlineKind::Emphasis(children)
                | InlineKind::Strong(children)
                | InlineKind::Delete(children) => self.has_literal_wiki_opening(self.document.inlines(*children)),
                _ => false,
            }
        })
    }

    // Contiguous spans with canonical spelling can be emitted as one source
    // line. Reflow and markup that needs normalization still go through Prose.
    pub(super) fn source_inline_line(&self, block: &Block, nodes: &[Inline]) -> Option<&'a str> {
        let text = match nodes {
            [
                Inline {
                    kind: InlineKind::Text,
                    span,
                },
            ] => self.text(*span),
            [first, ..] if block.lines.len() == 1 => {
                let mut end = first.span.start;
                for node in nodes {
                    if end != node.span.start {
                        return None;
                    }
                    match node.kind {
                        InlineKind::Text | InlineKind::Escape | InlineKind::Autolink => {}
                        InlineKind::CodeSpan(code)
                            if can_keep_code_span(self.text(node.span), code.width) => {}
                        _ => return None,
                    }
                    end = node.span.end;
                }
                self.text(first.span.start..end)
            }
            _ => return None,
        };
        let text = text.trim_matches(' ');
        normalized_spaces(text).then_some(text)
    }

    pub(super) fn table_cell_text(&self, block: &Block, cell: &TableCell) -> Cow<'a, str> {
        let nodes = self.document.inlines(cell.children);
        // The parser already trims the cell. Simple content can keep its spelling.
        match nodes {
            [] => return Cow::Borrowed(""),
            [node] => {
                let raw = self.text(node.span);
                let unchanged = match node.kind {
                    InlineKind::Text => normalized_spaces(raw),
                    InlineKind::CodeSpan(code) => can_keep_code_span(raw, code.width),
                    InlineKind::Autolink | InlineKind::Escape | InlineKind::Html => true,
                    InlineKind::Extension(extension) => extension != InlineExtension::MdxComment,
                    _ => false,
                };
                if unchanged {
                    return Cow::Borrowed(raw);
                }
            }
            _ => {}
        }

        let source = InlineSource::new(self.document, block, nodes);
        // Cells occupy one source line. Keep unchanged inline runs together
        // and materialize their prefix only if normalization changes it.
        let mut prose = Prose::new(&source, ProseWrap::Preserve, "", ProseBuffers::default());
        prose.borrow_line(cell.span, Separation::None);
        let scope = EmphasisScope::new(&source, nodes);
        let context = scope.context();
        self.collect_inlines(block, nodes, Separation::SourceLine, context, &mut prose);
        if prose.remaining.is_some() {
            debug_assert!(prose.words.is_empty());
            return Cow::Borrowed(prose.current.text(self.document.source));
        }
        Cow::Owned(prose.into_text())
    }

    fn collect_inlines(
        &self,
        block: &Block,
        nodes: &[Inline],
        soft_break: Separation,
        context: Emphasis<'_>,
        prose: &mut Prose<'_>,
    ) {
        for (index, node) in nodes.iter().enumerate() {
            match &node.kind {
                InlineKind::Text => prose.source_text(node.span),
                InlineKind::Escape | InlineKind::Autolink => prose.source_atom(node.span),
                InlineKind::Extension(InlineExtension::MdxComment) => {
                    let text = self.inline_source(block, node.span);
                    let body = text[1..text.len() - 1].trim();
                    prose.append(
                        &format!("{{/* {} */}}", body[2..body.len() - 2].trim()),
                        Fragment::Html,
                    );
                }
                InlineKind::Html
                | InlineKind::Extension(InlineExtension::MdxJsx | InlineExtension::MdxExpression) => {
                    prose.append(&self.inline_source(block, node.span), Fragment::Html)
                }
                InlineKind::Recovery(_) => {
                    prose.atom(&self.inline_source(block, node.span));
                }
                InlineKind::SoftBreak | InlineKind::HardBreak => {
                    let separation = if matches!(node.kind, InlineKind::SoftBreak)
                        && !self.text(node.span).starts_with(' ')
                        && ends_with_unescaped_backslash(
                            &self.document.source[..node.span.start as usize],
                        ) {
                        // A literal URL can consume the backslash. Keep the
                        // same boundary for readers without literal links.
                        Separation::ExplicitLine
                    } else if matches!(node.kind, InlineKind::SoftBreak) {
                        soft_break
                    } else if self.text(node.span).starts_with('\\') {
                        prose.atom("\\");
                        Separation::ExplicitLine
                    } else {
                        Separation::SpaceHardBreak
                    };
                    prose.separate(separation);
                    if let Some(prefix) = prose.source.paragraph_break_prefix(
                        node.span,
                        separation,
                        nodes.get(index + 1),
                    ) {
                        prose.current.prefix = prefix;
                    }
                }
                InlineKind::Extension(_) | InlineKind::CodeSpan(_) => {
                    let raw = self.text(node.span);
                    let canonical = match node.kind {
                        InlineKind::CodeSpan(code) => can_keep_code_span(raw, code.width),
                        _ => true,
                    };
                    // A borrowed source span lies entirely on the current line.
                    if canonical && prose.extend_span(node.span) {
                        continue;
                    }
                    // Each cell has its own inline group and cannot cross a row.
                    let table_cell = matches!(block.kind, BlockKind::Table(_));
                    let multiline = if table_cell {
                        None
                    } else {
                        prose.source.lines_if_multiline(node.span)
                    };
                    // Literal continuation lines omit the hanging indent.
                    let column = self.prefix_columns - prose.alignment.len();
                    if let Some(lines) = multiline
                        && (prose.wrap == ProseWrap::Preserve
                            || !matches!(node.kind, InlineKind::CodeSpan(_)))
                        && let Some(text) = prose.source.multiline_literal(node, lines, column)
                    {
                        prose.atom(&text);
                        continue;
                    }

                    if let InlineKind::CodeSpan(code) = node.kind
                        && (multiline.is_some() || !canonical)
                    {
                        write_code_span(
                            &code.value(self.document.source, node.span, &block.lines),
                            code.width,
                            node.span.start,
                            raw,
                            table_cell,
                            prose,
                        );
                    } else {
                        prose.atom(raw);
                    }
                }
                InlineKind::Emphasis(children) | InlineKind::Strong(children) => {
                    let children = self.document.inlines(*children);
                    let (marker, context) = context.pair(nodes, index, children);
                    self.inline_container(block, children, soft_break, marker, context, prose);
                }
                InlineKind::Delete(children) => {
                    let children = self.document.inlines(*children);
                    let context = context.inside_inline();
                    let marker = if self.text(node.span).starts_with("~~") {
                        "~~"
                    } else {
                        "~"
                    };
                    self.inline_container(block, children, soft_break, marker, context, prose);
                }
                InlineKind::Link(link) | InlineKind::Image(link) => {
                    let link = self.document.link(*link);
                    let protect = prose.reference_suffix_can_reflow(block, node, link);
                    self.link(
                        block,
                        (node, link),
                        nodes[..index].last(),
                        soft_break,
                        context,
                        prose,
                    );
                    if protect {
                        if prose.remaining.is_some() {
                            prose.materialize();
                        }
                        prose.reference_suffixes.push(ReferenceSuffix {
                            word: prose.words.len(),
                            marker: prose.buffer.len(),
                        });
                    }
                }
            }
        }
    }

    fn inline_source(&self, block: &Block, span: Span) -> Cow<'a, str> {
        let text = self.text(span);
        if memchr::memchr2(b'\r', b'\n', text.as_bytes()).is_some() {
            Cow::Owned(block.logical_text(self.document.source, span))
        } else {
            Cow::Borrowed(text)
        }
    }

    fn inline_container(
        &self,
        block: &Block,
        children: &[Inline],
        soft_break: Separation,
        marker: &str,
        context: Emphasis<'_>,
        prose: &mut Prose<'_>,
    ) {
        prose.atom(marker);
        if let [
            Inline {
                kind: InlineKind::Text,
                span,
            },
        ] = children
        {
            prose.source_text(*span);
        } else {
            self.collect_inlines(block, children, soft_break, context, prose);
        }
        prose.atom(marker);
    }

    fn link(
        &self,
        block: &Block,
        (node, link): (&Inline, &Link),
        previous: Option<&Inline>,
        soft_break: Separation,
        context: Emphasis<'_>,
        prose: &mut Prose<'_>,
    ) {
        let children = self.document.inlines(link.children);
        let image = matches!(node.kind, InlineKind::Image(_));
        // A plain inline link stays together even in reflowed prose. When its
        // destination needs a new spelling, only rewrite that part.
        if let LinkTarget::Inline {
            destination,
            title: None,
        } = link.target
            && let Some([open, close]) = link.target_delimiters
            && link.brackets[1].end == open.start
            && open.end == destination.start
            && destination.end == close.start
            && close.end == node.span.end
            && matches!(
                children,
                [Inline {
                    kind: InlineKind::Text,
                    ..
                }]
            )
            && normalized_spaces(self.text(link.label))
        {
            let raw = self.text(destination);
            let value = link_text::destination(raw, &block.kind);
            if std::ptr::eq(raw, &*value) {
                prose.source_atom(node.span);
            } else {
                prose.source_atom((node.span.start..open.end).into());
                prose.atom(&value);
                prose.atom(")");
            }
            return;
        }
        // Only wrapping needs to distinguish visible brackets from inline markup.
        let wrap_unresolved =
            (prose.wrap == ProseWrap::Always).then(|| unresolved_reference(self.document, link));
        let bracket_fragment = if wrap_unresolved == Some(true) {
            Fragment::Text
        } else {
            Fragment::Inline
        };
        let unresolved =
            || wrap_unresolved.unwrap_or_else(|| unresolved_reference(self.document, link));
        let wrap_label = !image
            && prose.wrap == ProseWrap::Always
            && matches!(link.target, LinkTarget::Reference { .. });
        if let LinkTarget::Reference {
            kind: kind @ (ReferenceKind::Collapsed | ReferenceKind::Shortcut),
            ..
        } = link.target
        {
            // A shortcut or collapsed reference uses its visible label as the lookup key.
            let label = self.inline_source(block, link.label);
            let unresolved = unresolved();
            let plain = !image
                && children.iter().all(|child| {
                    matches!(
                        child.kind,
                        InlineKind::Text | InlineKind::SoftBreak | InlineKind::Escape
                    )
                });
            let fold = plain || !unresolved && self.reference_label_can_fold(children);
            let preserve_break = !image
                && self.document.syntax().extensions.wiki_links
                && self.reference_label_would_form_wiki_link(
                    &label,
                    kind,
                    node.span.end,
                    prose.current_text(),
                    unresolved,
                );
            prose.append(if image { "![" } else { "[" }, bracket_fragment);
            let context = context.inside_unresolved_reference();
            if !image
                && unresolved
                && !preserve_break
                && children.iter().any(|child| {
                    matches!(child.kind, InlineKind::Emphasis(_) | InlineKind::Strong(_))
                })
                && self.document.definitions.is_empty()
            {
                self.collect_inlines(block, children, soft_break, context, prose);
            } else if !preserve_break
                && !image
                && fold
                && (wrap_label || self.prose_wrap == ProseWrap::Preserve && label.contains('\n'))
            {
                self.reference_words(block, children, prose);
            } else if fold && !preserve_break {
                prose.atom(&collapse_label(label));
            } else if !image && self.document.definitions.is_empty() && label.contains('\n') {
                // Without definitions the brackets are prose. Keep the breaks
                // that prevent them from becoming a wiki link.
                let soft_break = if preserve_break {
                    Separation::HardLine
                } else {
                    soft_break
                };
                self.collect_inlines(block, children, soft_break, context, prose);
            } else {
                prose.atom(&label);
            }
            let closing = if kind == ReferenceKind::Collapsed {
                "][]"
            } else {
                "]"
            };
            prose.append(closing, bracket_fragment);
            return;
        }

        // A visible label after literal brackets can double as their reference
        // key. A resolved link has already consumed its own closing bracket.
        let adjacent = !self.document.definitions.is_empty()
            && prose.current_text().ends_with(']')
            && previous.is_some_and(|before| match before.kind {
                InlineKind::Text => true,
                InlineKind::Link(id) | InlineKind::Image(id) => {
                    unresolved_reference(self.document, self.document.link(id))
                }
                _ => false,
            });
        let write_label = |out: &mut Prose<'_>| {
            out.append("[", bracket_fragment);
            let opening = out.current;
            let words = out.words.len();
            let suffixes = out.reference_suffixes.len();
            let scope = EmphasisScope::link_label(out.source, link);
            let context = if unresolved() {
                context.inside_unresolved_reference()
            } else {
                context.inside_resolved_link(&scope)
            };
            self.collect_inlines(block, children, soft_break, context, out);
            // Each word boundary in the flat buffer is already a space, as
            // required by reference lookup. Never lay out the subtree twice.
            if adjacent
                && self
                    .document
                    .definition(&out.buffer[opening.end..])
                    .is_some()
            {
                out.words.truncate(words);
                out.reference_suffixes.truncate(suffixes);
                out.buffer.truncate(opening.end);
                out.current = opening;
                out.atom(&self.inline_source(block, link.label));
            }
            out.append("]", bracket_fragment);
        };
        // The second label of a full reference supplies the key. The first
        // can wrap between inline atoms, independently of their contents.
        if wrap_label {
            write_label(prose);
        } else if let Some(label) = self.source_link_label(block, node, link, children) {
            prose.append(&label, bracket_fragment);
        } else {
            // The brackets bound the inline layout. They retain spaces and breaks
            // at both edges, including a hard break immediately before the closer.
            let label_wrap = if prose.wrap == ProseWrap::Always {
                ProseWrap::Never
            } else {
                prose.wrap
            };
            let mut label = Prose::new(
                prose.source,
                label_wrap,
                prose.alignment,
                ProseBuffers {
                    text: std::mem::take(&mut prose.label_buffer),
                    ..Default::default()
                },
            );
            write_label(&mut label);
            let label = label.into_text();
            prose.append(&label, bracket_fragment);
            prose.label_buffer = label;
        }
        match &link.target {
            LinkTarget::Reference {
                label: Some(label), ..
            } => {
                prose.append("[", bracket_fragment);
                prose.atom(&collapse_label(self.inline_source(block, *label)));
                prose.append("]", bracket_fragment);
            }
            LinkTarget::Reference { label: None, .. } => {}
            LinkTarget::Inline { destination, title } => {
                let value = link_text::destination(self.text(*destination), &block.kind);
                // Keep the delimiters with an unchanged, contiguous destination.
                if title.is_none()
                    && let Some([open, close]) = link.target_delimiters
                    && let Some(target) = self
                        .document
                        .source
                        .get(open.start as usize..close.end as usize)
                    && let Some(inner) = target.strip_prefix('(').and_then(|s| s.strip_suffix(')'))
                    && std::ptr::eq(inner, &*value)
                {
                    prose.atom(target);
                    return;
                }
                prose.atom("(");
                prose.atom(&value);
                if let Some(title) = title.and_then(|span| self.title(block, span)) {
                    prose.atom(" ");
                    prose.atom(&title);
                }
                prose.atom(")");
            }
        }
    }

    fn source_link_label(
        &self,
        block: &Block,
        node: &Inline,
        link: &Link,
        children: &[Inline],
    ) -> Option<Cow<'a, str>> {
        let span = Span::from(node.span.start..link.brackets[1].end);
        if matches!(node.kind, InlineKind::Image(_)) {
            return Some(self.inline_source(block, span));
        }
        if !matches!(
            children,
            [Inline {
                kind: InlineKind::Text,
                ..
            }]
        ) {
            return None;
        }
        // A normalized span also proves that every label it contains is normalized.
        if span.start <= link.label.start && link.label.end <= span.end {
            let bracketed = self.text(span);
            if normalized_spaces(bracketed) {
                return Some(Cow::Borrowed(bracketed));
            }
        }
        // An edited label may lie elsewhere, or its delimiters may need projection.
        normalized_spaces(self.text(link.label)).then(|| self.inline_source(block, span))
    }

    fn reference_label_would_form_wiki_link(
        &self,
        label: &str,
        kind: ReferenceKind,
        end: u32,
        prefix: &str,
        unresolved: bool,
    ) -> bool {
        let Some(prefix) = prefix.strip_suffix('[') else {
            return false;
        };
        // Escaping the outer bracket leaves a real reference free to wrap.
        // An unresolved pair is still literal wiki-style text.
        if !label.contains('\n') || !unresolved && ends_with_unescaped_backslash(prefix) {
            return false;
        }
        // The first closing bracket must start a pair, even in an escape.
        // Folding retains a space between brackets that were separated.
        match label.split_once(']') {
            Some((_, after)) => after.is_empty() || after.starts_with(']'),
            None => {
                kind == ReferenceKind::Shortcut
                    && self.document.source.as_bytes().get(end as usize) == Some(&b']')
            }
        }
    }

    // The visible text of a shortcut or collapsed reference is also its
    // identifier. Only break between words, keeping every inline delimiter
    // and opaque value exactly as written.
    fn reference_words(&self, block: &Block, nodes: &[Inline], prose: &mut Prose<'_>) {
        for (index, node) in nodes.iter().enumerate() {
            match node.kind {
                InlineKind::Text => prose.source_text(node.span),
                InlineKind::SoftBreak if prose.wrap == ProseWrap::Always => {
                    // Identifier whitespace always folds to a space, even between CJK characters.
                    prose.separate(Separation::Space);
                }
                InlineKind::SoftBreak => {
                    prose.separate(Separation::SourceLine);
                    if let Some(prefix) = prose.source.paragraph_break_prefix(
                        node.span,
                        Separation::SourceLine,
                        nodes.get(index + 1),
                    ) {
                        prose.current.prefix = prefix;
                    }
                }
                InlineKind::Emphasis(group)
                | InlineKind::Strong(group)
                | InlineKind::Delete(group) => {
                    let children = self.document.inlines(group);
                    if let (Some(first), Some(last)) = (children.first(), children.last()) {
                        prose.atom(self.text(node.span.start..first.span.start));
                        self.reference_words(block, children, prose);
                        prose.atom(self.text(last.span.end..node.span.end));
                    }
                }
                _ => prose.atom(&self.inline_source(block, node.span)),
            }
        }
    }

    fn reference_label_can_fold(&self, nodes: &[Inline]) -> bool {
        nodes.iter().all(|node| match &node.kind {
            InlineKind::HardBreak => false,
            // Folding part of an opaque value could change what the link shows.
            InlineKind::CodeSpan(_)
            | InlineKind::Html
            | InlineKind::Extension(_)
            | InlineKind::Recovery(_) => {
                let raw = self.text(node.span);
                label_whitespace_is_normalized(raw)
            }
            InlineKind::Emphasis(children)
            | InlineKind::Strong(children)
            | InlineKind::Delete(children) => {
                self.reference_label_can_fold(self.document.inlines(*children))
            }
            _ => true,
        })
    }

    fn title(&self, block: &Block, span: Span) -> Option<Cow<'a, str>> {
        link_text::title(
            self.inline_source(block, span),
            self.single_quote,
            &block.kind,
        )
    }

    pub(super) fn definition(
        &self,
        block: &Block,
        definition: &Definition,
        alignment: &str,
        writer: &mut Writer<'a>,
    ) {
        let label = self.inline_source(block, definition.label);
        writer.text("[");
        writer.text(collapse_label(label));
        writer.text("]:");
        let destination = link_text::destination(self.text(definition.destination), &block.kind);
        let title = definition.title.and_then(|span| self.title(block, span));
        // Indentation inside a multiline link title belongs to the title itself.
        if let Some(title) = title.as_deref().filter(|text| text.contains('\n')) {
            writer.space();
            writer.text(destination);
            writer.space();
            write_inline_lines(writer, title, alignment);
            return;
        }
        if self.prose_wrap != ProseWrap::Always {
            writer.space();
            writer.text(destination);
            if let Some(title) = title {
                writer.space();
                writer.text(title);
            }
            return;
        }
        writer.group(false, |writer| {
            writer.indent(|writer| {
                if can_continue_link_definition(&destination, self.document.syntax()) {
                    writer.line();
                } else {
                    writer.space();
                }
                writer.text(destination);
                if let Some(title) = title {
                    writer.line();
                    writer.text(title);
                }
            });
        });
    }
}

fn unresolved_reference(document: &Document<'_>, link: &Link) -> bool {
    matches!(link.target, LinkTarget::Reference { identifier, .. }
        if document.reference_definition(identifier).is_none())
}

fn is_markdown_punctuation(ch: char) -> bool {
    ch.is_ascii_punctuation() || (!ch.is_alphanumeric() && !ch.is_whitespace() && ch >= '\u{2000}')
}

fn write_separator(writer: &mut Writer<'_>, separation: Separation) {
    match separation {
        Separation::None => {}
        Separation::Space => writer.line(),
        Separation::SourceLine | Separation::HardLine | Separation::ExplicitLine => {
            writer.hard_line()
        }
        Separation::SoftLineAfterBackslash | Separation::SpaceHardBreak => {
            writer.literal_line_with_indent();
        }
    }
}

// A single backtick is already minimal. Only spaces at both ends
// can need trimming on one line. Table pipes are already escaped.
fn can_keep_code_span(raw: &str, width: u32) -> bool {
    width == 1 && !(raw.starts_with("` ") && raw.ends_with(" `"))
}

fn write_code_span(
    value: &str,
    original_width: u32,
    start: u32,
    raw: &str,
    table_cell: bool,
    prose: &mut Prose<'_>,
) {
    let width = if let Some(first) = value.find('`') {
        let runs: HashSet<_> = value.as_bytes()[first..]
            .split(|&byte| byte != b'`')
            .filter(|run| !run.is_empty())
            .map(<[u8]>::len)
            .collect();
        let mut width = 1;
        while runs.contains(&width) {
            width += 1;
        }
        width
    } else {
        1
    };
    let original = &raw[..original_width as usize];
    let marker = if width < original.len() && prose.source.literal_tick_precedes(width, start) {
        Cow::Borrowed(original)
    } else if let Some(shorter) = original.get(..width) {
        Cow::Borrowed(shorter)
    } else {
        Cow::Owned("`".repeat(width))
    };
    let pad = value.starts_with('`')
        || value.ends_with('`')
        || (value.starts_with(' ')
            && value.ends_with(' ')
            && value.bytes().any(|byte| byte != b' '));
    let spelling = if table_cell && value.contains('|') {
        Cow::Owned(value.replace('|', r"\|"))
    } else {
        Cow::Borrowed(value)
    };
    // A canonical source spelling can be emitted in one piece.
    if width == original.len()
        && !pad
        && raw.get(width..raw.len().saturating_sub(width)) == Some(&*spelling)
        && raw.ends_with(&*marker)
    {
        prose.atom(raw);
        return;
    }
    prose.atom(&marker);
    if pad {
        prose.atom(" ");
    }
    prose.atom(&spelling);
    if pad {
        prose.atom(" ");
    }
    prose.atom(&marker);
}

enum TextSpacing {
    Unbroken,
    Spaced,
    // Byte offset of the first tab, line ending or pair of spaces.
    Irregular(usize),
}

fn normalized_spaces(text: &str) -> bool {
    !matches!(text_spacing(text.as_bytes()), TextSpacing::Irregular(_))
}

fn text_spacing(text: &[u8]) -> TextSpacing {
    let mut tail = text;
    let mut has_space = false;
    // Overlap windows by at least one byte so adjacent lanes also catch
    // double spaces that straddle a window boundary.
    while let Some(block) = tail.first_chunk::<16>() {
        let bytes = u8x16::from_array(*block);
        // Index 16 shifts in a zero at the end.
        let next = bytes.swizzle_dyn(u8x16::from_array([
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
        ]));
        let spaces = bytes.simd_eq(u8x16::splat(b' '));
        let irregular = bytes.simd_eq(u8x16::splat(b'\t'))
            | bytes.simd_eq(u8x16::splat(b'\r'))
            | bytes.simd_eq(u8x16::splat(b'\n'))
            | (spaces & next.simd_eq(u8x16::splat(b' ')));
        if let Some(lane) = irregular.first_set() {
            return TextSpacing::Irregular(text.len() - tail.len() + lane);
        }
        has_space |= spaces.any();
        if tail.len() == 16 {
            tail = &[];
            break;
        }
        // Anchor the final window to the end to avoid a scalar tail.
        tail = &tail[(tail.len() - 16).min(15)..];
    }
    let mut previous_space = false;
    for (index, &byte) in tail.iter().enumerate() {
        if matches!(byte, b'\t' | b'\r' | b'\n') {
            return TextSpacing::Irregular(index);
        }
        if byte == b' ' && previous_space {
            return TextSpacing::Irregular(index - 1);
        }
        previous_space = byte == b' ';
        has_space |= previous_space;
    }
    if has_space {
        TextSpacing::Spaced
    } else {
        TextSpacing::Unbroken
    }
}

fn label_whitespace_is_normalized(label: &str) -> bool {
    normalized_spaces(label) && !label.as_bytes().contains(&0x0c)
}

fn collapse_label(label: Cow<'_, str>) -> Cow<'_, str> {
    if label_whitespace_is_normalized(&label) {
        return label;
    }
    let mut normalized = String::with_capacity(label.len());
    let mut in_whitespace = false;
    for ch in label.chars() {
        if ch.is_ascii_whitespace() {
            if !in_whitespace {
                normalized.push(' ');
                in_whitespace = true;
            }
        } else {
            normalized.push(ch);
            in_whitespace = false;
        }
    }
    Cow::Owned(normalized)
}

// Return the number of following words that must stay on this line to keep it prose.
fn protect_line_start(
    text: &str,
    following: &mut [Word],
    buffer: &str,
    wrap: ProseWrap,
    block_math: BlockMath,
    paragraph_start: bool,
    bullet: Option<u8>,
) -> usize {
    let Some(next) = following.first_mut() else {
        return 0;
    };
    // A Setext marker alone after a required break underlines the paragraph.
    if !paragraph_start && setext_marker(text) {
        next.keep_with_previous = true;
    }
    let fence = match text.as_bytes().first().copied() {
        Some(b'+' | b'-' | b'*' | b'0'..=b'9')
            if next.before == Separation::SourceLine
                && list_marker_can_interrupt(text) == Some(true) =>
        {
            // Only a list item with content can interrupt a paragraph.
            next.before = Separation::HardLine;
            return 0;
        }
        Some(marker @ (b'*' | b'_' | b'-')) if text.bytes().all(|byte| byte == marker) => {
            let width = text.len() + usize::from(bullet == Some(marker));
            return protect_thematic_break(following, buffer, marker, width);
        }
        Some(b'$') if wrap == ProseWrap::Always && starts_block_math(text, block_math) => '$',
        Some(b'`')
            if wrap == ProseWrap::Always
                && text.starts_with("```")
                && !text.trim_start_matches('`').contains('`') =>
        {
            '`'
        }
        // A complete tag alone on the first line would start an HTML block.
        Some(b'<')
            if paragraph_start && wrap == ProseWrap::Always && is_standalone_html_tag(text) =>
        {
            return 1;
        }
        _ => return 0,
    };
    words_through_delimiter(following, buffer, fence)
}

// Another delimiter on this line rules out a math block or a backtick fence.
fn words_through_delimiter(following: &[Word], buffer: &str, fence: char) -> usize {
    following
        .iter()
        .take_while(|word| word.before == Separation::Space)
        .position(|word| word.text(buffer).contains(fence))
        .map_or(0, |offset| offset + 1)
}

fn protect_thematic_break(
    following: &mut [Word],
    buffer: &str,
    marker: u8,
    mut width: usize,
) -> usize {
    for (offset, next) in following.iter_mut().enumerate() {
        let part = next.text(buffer).trim_end_matches([' ', '\t']);
        let same_marker = part.bytes().all(|byte| {
            byte == marker || next.before == Separation::SourceLine && matches!(byte, b' ' | b'\t')
        });
        match (next.before, same_marker) {
            (Separation::Space, true) => {
                width += part.len();
                continue;
            }
            // Include the first word that rules out a thematic break.
            (Separation::Space, false) if width >= 3 => return offset + 1,
            // Joining marker-only lines could make a thematic break.
            (Separation::SourceLine, true) => next.before = Separation::HardLine,
            _ => {}
        }
        break;
    }
    0
}

fn is_table_delimiter_start(first: Option<&u8>) -> bool {
    matches!(first, Some(b'|' | b':' | b'-'))
}

fn setext_marker(word: &str) -> bool {
    let first = word.as_bytes().first().copied();
    matches!(first, Some(b'-' | b'=')) && word.bytes().all(|byte| Some(byte) == first)
}

fn keep_source_break(following: &mut [Word]) {
    if let Some(next) = following.first_mut()
        && next.before == Separation::SourceLine
    {
        next.before = Separation::HardLine;
    }
}

fn can_reflow_before_next_line(
    previous: &str,
    line: &str,
    following: &mut [Word],
    buffer: &str,
    tables: bool,
) -> bool {
    let Some((next, rest)) = following.split_first_mut() else {
        return true;
    };
    let text = next.text(buffer);
    if setext_marker(text) || next.prefix == LinePrefix::Escape {
        return true;
    }
    // A bare marker that could start a list keeps an indented block opener
    // on its own line. Otherwise the opener will join this line as well.
    if next.before == Separation::SourceLine && next.prefix == LinePrefix::JoinOrIndent {
        return list_marker_can_interrupt(line) != Some(true);
    }
    // Joining can change the column count of a potential table header. Keep
    // both boundaries of the delimiter stable across formatting passes.
    if tables
        && is_table_delimiter_start(text.as_bytes().first())
        && is_table_delimiter_row(text)
        && (next.prefix == LinePrefix::JoinOrIndent || previous.contains('|'))
    {
        keep_source_break(rest);
        return false;
    }
    true
}

fn protect_trailing_backslash(word: &mut Word, previous: &str) {
    if word.before == Separation::HardLine && ends_with_unescaped_backslash(previous) {
        // A single trailing space keeps the source newline a soft break.
        word.before = Separation::SoftLineAfterBackslash;
    }
}

pub(super) fn ends_with_unescaped_backslash(text: &str) -> bool {
    text.ends_with('\\') && text.bytes().rev().take_while(|&b| b == b'\\').count() % 2 == 1
}

const MAX_ORDERED_MARKER_DIGITS: usize = 9;

#[inline]
pub(super) fn starts_with_list_marker(line: &str) -> bool {
    match line.as_bytes() {
        [b'+' | b'*' | b'-'] | [b'+' | b'*' | b'-', b' ' | b'\t', ..] => true,
        [b'0'..=b'9', ..] => starts_with_ordered_marker(line),
        _ => false,
    }
}

#[cold]
fn starts_with_ordered_marker(line: &str) -> bool {
    // The first byte is a digit. Stop at the punctuation so ordinary
    // numbers do not require scanning the rest of the word.
    let bytes = line.as_bytes();
    let mut i = 1;
    while i <= MAX_ORDERED_MARKER_DIGITS {
        match bytes.get(i) {
            Some(b'0'..=b'9') => i += 1,
            Some(b'.' | b')') => return matches!(bytes.get(i + 1), None | Some(b' ' | b'\t')),
            _ => return false,
        }
    }
    false
}

// Only an unordered marker or the number one can interrupt when it gains item text.
fn list_marker_can_interrupt(word: &str) -> Option<bool> {
    if matches!(word, "+" | "-" | "*") {
        return Some(true);
    }
    ordered_marker(word).map(|digits| digits.trim_start_matches('0') == "1")
}

fn ordered_marker(word: &str) -> Option<&str> {
    word.strip_suffix(['.', ')']).filter(|digits| {
        !digits.is_empty()
            && digits.len() <= MAX_ORDERED_MARKER_DIGITS
            && digits.bytes().all(|byte| byte.is_ascii_digit())
    })
}

fn ends_in_cjk(text: &str) -> bool {
    !text.as_bytes().last().is_some_and(u8::is_ascii)
        && text
            .chars()
            .next_back()
            .is_some_and(|ch| is_cj(ch) || is_hangul(ch))
}

fn has_ambiguous_cjk_boundary(previous: &str, next: &str) -> bool {
    if previous.as_bytes().last().is_some_and(u8::is_ascii)
        && next.as_bytes().first().is_some_and(u8::is_ascii)
    {
        return false;
    }
    let (Some(previous), Some(next)) = (previous.chars().next_back(), next.chars().next()) else {
        return false;
    };
    (is_cj(previous) && (!is_hangul(next) || is_markdown_punctuation(previous)))
        || (is_cj(next) && (!is_hangul(previous) || is_markdown_punctuation(next)))
}

fn is_cj(character: char) -> bool {
    matches!(character,
        '\u{2e80}'..='\u{303f}' | '\u{3040}'..='\u{30ff}' | '\u{31c0}'..='\u{31ef}'
        | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}'
        | '\u{ff00}'..='\u{ffef}' | '\u{20000}'..='\u{323af}')
}

fn is_hangul(character: char) -> bool {
    matches!(character,
        '\u{1100}'..='\u{11ff}' | '\u{3130}'..='\u{318f}' | '\u{ac00}'..='\u{d7ff}')
}
