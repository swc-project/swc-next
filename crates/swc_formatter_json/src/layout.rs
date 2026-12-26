//! Each closed group records the index past its children and its width on
//! a single line. Leading line comments always break. Other comments need
//! the Doc builder, which takes over the layout and remaining events.

use std::borrow::Cow;

use swc_next_formatter_core::{format_number, measure_text_width};
use swc_next_formatter_host::FormatContext;
use swc_next_json_parser::{Event, EventKind, Sink, Span, span_text};

use super::{
    DocBuilder, Formatter, Items, SyntaxOptions, has_blank_line, has_newline, ignore::is_directive,
};

pub(super) const MUST_BREAK: u32 = u32::MAX;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Group {
    Object,
    Array,
    Numbers,
}

#[derive(Clone, Copy)]
pub(super) enum Value<'a> {
    Text(&'a str),
    /// The index after the last child, or zero while the group is open.
    Group(Group, u32),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Gap {
    Normal,
    Break,
    Blank,
}

pub(super) struct Node<'a> {
    // A separate key, or the value token itself. Keep these fields next
    // to the gap so a token's padding doesn't enlarge every layout node.
    kind: EventKind,
    span: Span,
    pub value: Value<'a>,
    pub width: u32,
    pub gap: Gap,
}

// Index standalone line comments by the node they precede. A comment
// with no node yet is still pending if we switch to the Doc builder.
pub(super) struct LeadingComment {
    node: u32,
    span: Span,
    blank_after: bool,
}

impl LeadingComment {
    pub fn take<'a>(
        leading: &mut &[Self],
        node: usize,
        source: &'a str,
    ) -> Option<(&'a str, bool)> {
        let (comment, rest) = leading.split_first()?;
        if comment.node as usize != node {
            return None;
        }
        *leading = rest;
        Some((span_text(source, comment.span), comment.blank_after))
    }
}

// At most one separator and one unfinished property can precede a value.
// Punctuation is one byte long, so its end offset suffices. Zero means absent.
#[derive(Default)]
struct Pending {
    comma: u32,
    key: Span,
    colon: u32,
}

struct Open {
    start: u32,
    index: usize,
    group: Group,
    width: u32,
    items: Items,
    has_blank: bool,
}

impl Open {
    fn before(&mut self, mut gap: &[u8], kind: EventKind, syntax: SyntaxOptions) -> Gap {
        if self.group == Group::Numbers && !matches!(kind, EventKind::Number | EventKind::Integer) {
            self.group = Group::Array;
        }
        if self.items.count == 0 {
            if self.group == Group::Object && syntax.preserve_object_breaks && has_newline(gap) {
                self.width = MUST_BREAK;
                return Gap::Break;
            }
            return Gap::Normal;
        }
        if gap.len() < 2 {
            return Gap::Normal;
        }
        // Skip trailing indentation in chunks so the blank-line check
        // usually sees just the line ending. Keep commas and CRLF intact.
        while let Some(rest) = gap
            .strip_suffix(b"    ")
            .or_else(|| gap.strip_suffix(b"\t\t"))
        {
            gap = rest;
        }
        if has_blank_line(gap) {
            self.has_blank = true;
            Gap::Blank
        } else {
            Gap::Normal
        }
    }

    fn close(self, spacing: bool) -> (Group, u32) {
        let group = match self.group {
            Group::Numbers if self.items.count < 2 => Group::Array,
            group => group,
        };
        // Account for all ", " separators once, after the final item.
        let commas = self.items.count.saturating_sub(1) as u32;
        let width = self.width.saturating_add(commas.saturating_mul(2));
        let width = match group {
            Group::Object if self.has_blank => MUST_BREAK,
            Group::Object if spacing && self.items.count != 0 => width.saturating_add(2),
            Group::Numbers if self.has_blank => MUST_BREAK,
            Group::Array if self.items.is_matrix() => MUST_BREAK,
            _ => width,
        };
        (group, width)
    }
}

pub(super) struct Builder<'a, 'ctx> {
    context: FormatContext<'a, 'ctx>,
    source: &'a str,
    syntax: SyntaxOptions,
    pub nodes: Vec<Node<'a>>,
    pub leading: Vec<LeadingComment>,
    stack: Vec<Open>,
    pending: Pending,
    previous: Option<Event>,
    doc: Option<DocBuilder<'a>>,
}

impl<'a, 'ctx> Builder<'a, 'ctx> {
    pub fn new(context: FormatContext<'a, 'ctx>, source: &'a str, syntax: SyntaxOptions) -> Self {
        Self {
            context,
            source,
            syntax,
            nodes: Vec::new(),
            leading: Vec::new(),
            stack: Vec::new(),
            pending: Pending::default(),
            previous: None,
            doc: None,
        }
    }

    fn has_pending_comments(&self) -> bool {
        self.leading
            .last()
            .is_some_and(|comment| comment.node as usize == self.nodes.len())
    }

    // The first comment can start a document or object. Between items it
    // must follow a comma and a line break. A numeric prefix still needs
    // the fill builder to decide where its comments go.
    fn can_lead(&self, event: Event) -> bool {
        if self.pending.key.end != 0 || is_directive(self.source, event) {
            return false;
        }
        let Some(previous) = self.previous else {
            return true;
        };
        if previous.kind == EventKind::ObjectStart || self.has_pending_comments() {
            return true;
        }
        let comma = self.pending.comma;
        comma != 0
            && comma - 1 == previous.span.end
            && self
                .stack
                .last()
                .is_some_and(|open| open.group != Group::Numbers)
            && has_newline(&self.source.as_bytes()[comma as usize..event.span.start as usize])
    }

    #[cold]
    fn line_comment(&mut self, event: Event) {
        if !self.can_lead(event) {
            return self.doc_event(event);
        }
        if let Some(parent) = self.stack.last_mut() {
            parent.width = MUST_BREAK;
        }
        self.leading.push(LeadingComment {
            node: self.nodes.len() as u32,
            span: event.span,
            // The parser ends the span immediately before the line ending.
            blank_after: has_blank_line(&self.source.as_bytes()[event.span.end as usize..]),
        });
    }

    pub fn take_doc(&mut self) -> Option<DocBuilder<'a>> {
        // The Doc builder handles comment-only documents and syntax errors.
        if self.has_pending_comments() {
            return Some(self.doc_builder());
        }
        self.doc.take()
    }

    // Keep document dispatch out of the direct layout loop.
    #[cold]
    fn doc_event(&mut self, event: Event) {
        let doc = match &mut self.doc {
            Some(doc) => doc,
            None => {
                let doc = self.doc_builder();
                self.doc.insert(doc)
            }
        };
        doc.event(event);
    }

    // The parser keeps its cursor and stack. Only the consumer changes.
    #[cold]
    fn doc_builder(&mut self) -> DocBuilder<'a> {
        let mut doc = DocBuilder::new(self.context, self.source, self.syntax);
        // Estimate one instruction per eight bytes, capping the initial allocation
        // for documents dominated by long strings or comments.
        doc.formatter
            .writer
            .reserve_instructions((self.source.len() / 8).min(4096));
        for open in &self.stack {
            self.nodes[open.index].value = Value::Group(open.group, 0);
        }
        let mut leading = self.leading.as_slice();
        doc.write_layout(&self.nodes, &mut leading);
        doc.formatter.previous = if doc.prefix.numbers != 0 {
            // The open array has not decided between a fill and ordinary items.
            let start = self.stack.last().unwrap().start;
            Some(Event {
                kind: EventKind::ArrayStart,
                span: (start..start + 1).into(),
            })
        } else {
            self.previous
        };
        self.nodes = Vec::new();
        self.stack = Vec::new();
        self.pending.emit(&mut doc, leading);
        self.leading = Vec::new();
        doc
    }

    fn close(&mut self, kind: EventKind) {
        let open = self.stack.pop().unwrap();
        let index = open.index;
        let row = (open.items.count > 1).then_some(kind);
        // A group that must break never needs its key measured.
        let (group, mut width) = open.close(self.syntax.bracket_spacing);
        if width != MUST_BREAK
            && let Some(key) = self.nodes[index].key()
        {
            width = width.saturating_add(key_width(self.source, key));
        }
        self.nodes[index].width = width;
        self.nodes[index].value = Value::Group(group, self.nodes.len() as u32);
        if let Some(parent) = self.stack.last_mut() {
            parent.items.push(row);
            parent.width = parent.width.saturating_add(width);
        }
    }

    fn value(&mut self, event: Event) {
        use EventKind::*;
        let Event { kind, span } = event;
        let pending = std::mem::take(&mut self.pending);
        let key = pending.key;
        let start = if key.end == 0 { span.start } else { key.start };
        let gap = if let Some(parent) = self.stack.last_mut() {
            // Objects check the line after the preceding property. Arrays
            // check the line after the comma, including numeric fills.
            let previous = self.previous.unwrap().span.end;
            let before = if pending.comma == 0 || (key.end != 0 && previous + 1 < pending.comma) {
                previous
            } else {
                pending.comma
            };
            parent.before(
                &self.source.as_bytes()[before as usize..start as usize],
                kind,
                self.syntax,
            )
        } else {
            // Only a root container may need more than one node.
            let capacity = match kind {
                ObjectStart | ArrayStart => (self.source.len() / 24).min(8192),
                _ => 1,
            };
            self.nodes.reserve_exact(capacity);
            Gap::Normal
        };
        let origin = if key.end == 0 {
            event
        } else {
            Event {
                kind: Key,
                span: key,
            }
        };
        if matches!(kind, ObjectStart | ArrayStart) {
            let group = if kind == ObjectStart {
                Group::Object
            } else {
                Group::Numbers
            };
            self.stack.push(Open {
                start: span.start,
                index: self.nodes.len(),
                group,
                width: 2,
                items: Items::default(),
                has_blank: false,
            });
            self.nodes.push(Node {
                kind: origin.kind,
                span: origin.span,
                value: Value::Group(group, 0),
                width: 0,
                gap,
            });
            return;
        }
        let (origin, text) = if key.end != 0
            && kind != Number
            && &self.source.as_bytes()[key.end as usize..span.start as usize] == b": "
        {
            (event, span_text(self.source, (key.start..span.end).into()))
        } else {
            let raw = span_text(self.source, span);
            let text = if kind == Number {
                match format_number(raw) {
                    Cow::Borrowed(text) => text,
                    Cow::Owned(text) => self.context.allocator().alloc_str(&text),
                }
            } else {
                raw
            };
            (origin, text)
        };
        let mut width = 0;
        if let Some(parent) = self.stack.last_mut() {
            parent.items.push(None);
            if parent.width != MUST_BREAK || parent.group == Group::Numbers {
                // All values in an active numeric prefix are ASCII.
                width = if parent.group == Group::Numbers {
                    text.len() as u32
                } else {
                    text_width(text)
                };
                if origin.kind == Key {
                    width = width.saturating_add(key_width(self.source, key));
                }
                parent.width = parent.width.saturating_add(width);
            }
        }
        self.nodes.push(Node {
            kind: origin.kind,
            span: origin.span,
            value: Value::Text(text),
            width,
            gap,
        });
    }
}

impl Sink for Builder<'_, '_> {
    // Keep token dispatch in the parser loop. The transition to Doc stays cold.
    #[inline(always)]
    fn event(&mut self, event: Event) {
        use EventKind::*;

        if self.doc.is_some() {
            return self.doc_event(event);
        }
        match event.kind {
            Key => self.pending.key = event.span,
            Colon => self.pending.colon = event.span.end,
            Comma => self.pending.comma = event.span.end,
            ArrayEnd | ObjectEnd => {
                if self.has_pending_comments() {
                    return self.doc_event(event);
                }
                self.pending.comma = 0;
                self.close(event.kind);
                self.previous = Some(event);
            }
            ObjectStart | ArrayStart | String | Integer | Number | True | False | Null => {
                self.value(event);
                self.previous = Some(event);
            }
            LineComment => self.line_comment(event),
            BlockComment => self.doc_event(event),
            Invalid => unreachable!(),
        }
    }
}

impl Node<'_> {
    pub fn key(&self) -> Option<Span> {
        (self.kind == EventKind::Key).then_some(self.span)
    }
}

fn key_width(source: &str, key: Span) -> u32 {
    text_width(span_text(source, key)).saturating_add(2)
}

// JSON strings cannot contain unescaped bytes below 0x20. ASCII tokens
// and any joined ": " separator therefore occupy one column per byte.
fn text_width(text: &str) -> u32 {
    if text.is_ascii() {
        text.len() as u32
    } else {
        measure_text_width(text) as u32
    }
}

impl Pending {
    fn emit(&self, doc: &mut DocBuilder<'_>, leading: &[LeadingComment]) {
        if self.comma != 0 {
            doc.event(punctuation(EventKind::Comma, self.comma));
        }
        for comment in leading {
            doc.event(Event {
                kind: EventKind::LineComment,
                span: comment.span,
            });
        }
        if self.key.end != 0 {
            doc.event(Event {
                kind: EventKind::Key,
                span: self.key,
            });
        }
        if self.colon != 0 {
            doc.event(punctuation(EventKind::Colon, self.colon));
        }
    }
}

fn punctuation(kind: EventKind, end: u32) -> Event {
    Event {
        kind,
        span: (end - 1..end).into(),
    }
}

struct Frame {
    group: Group,
    first: usize,
    end: usize,
}

impl<'a> DocBuilder<'a> {
    // Closed groups have a known end. Leave the others on the formatter's
    // stack so it can consume the rest of the events.
    fn write_layout(&mut self, nodes: &[Node<'a>], leading: &mut &[LeadingComment]) {
        let mut frames = Vec::<Frame>::new();
        for (index, node) in nodes.iter().enumerate() {
            let parent = frames.last();
            if parent.is_some_and(|frame| frame.group == Group::Numbers) {
                self.push_number(Event {
                    kind: node.kind,
                    span: node.span,
                });
            } else {
                if let Some(frame) = parent {
                    self.formatter
                        .layout_separator(frame.group, frame.first == index, node.gap);
                }
                while let Some((text, blank_after)) =
                    LeadingComment::take(leading, index, self.formatter.source)
                {
                    self.formatter.writer.text(text);
                    self.formatter.writer.hard_line();
                    if blank_after {
                        self.formatter.writer.hard_line();
                    }
                }
                self.formatter.layout_node(node);
                if let Value::Group(group, end) = node.value {
                    frames.push(Frame {
                        group,
                        first: index + 1,
                        end: end as usize,
                    });
                }
            }
            while frames.last().is_some_and(|frame| frame.end == index + 1) {
                self.finish_group(frames.pop().unwrap());
            }
        }
    }

    fn push_number(&mut self, event: Event) {
        if let Some(&previous) = self.prefix.events.last() {
            // Only a Doc needs the exact position of the comma. The parser
            // validated a single separator in this comment-free gap.
            let gap = super::gap(self.formatter.source, previous, event);
            let offset = gap.iter().position(|&byte| byte == b',').unwrap();
            let end = previous.span.end + offset as u32 + 1;
            self.prefix.events.push(punctuation(EventKind::Comma, end));
        }
        self.prefix.events.push(event);
        self.prefix.numbers += 1;
    }

    fn finish_group(&mut self, frame: Frame) {
        let empty = frame.first == frame.end;
        let formatter = &mut self.formatter;
        if frame.group == Group::Numbers {
            formatter.numeric_array(&self.prefix.events, self.prefix.numbers);
            self.prefix.events.clear();
            self.prefix.numbers = 0;
        } else if !empty && formatter.options.trailing_commas {
            formatter.writer.if_break(",");
        }
        let object = frame.group == Group::Object;
        let kind = if object {
            EventKind::ObjectEnd
        } else {
            EventKind::ArrayEnd
        };
        formatter.close_group(kind, |f| {
            if !empty {
                f.group_edge(object);
            }
        });
    }
}

impl<'a> Formatter<'a> {
    fn layout_node(&mut self, node: &Node<'a>) {
        if let Some(key) = node.key() {
            self.writer.text(span_text(self.source, key));
            self.writer.text(": ");
        }
        match node.value {
            Value::Text(text) => {
                if let Some(container) = self.scopes.last_mut() {
                    container.items.push(None);
                }
                self.writer.text(text);
            }
            Value::Group(group, _) => self.open_group(group == Group::Object),
        }
    }

    fn layout_separator(&mut self, group: Group, first: bool, gap: Gap) {
        let object = group == Group::Object;
        if first {
            if gap == Gap::Break {
                self.writer.hard_line();
            } else {
                self.group_edge(object);
            }
        } else {
            self.writer.text(",");
            if gap == Gap::Blank {
                self.blank_line(!object);
            } else {
                self.writer.line();
            }
        }
    }
}
