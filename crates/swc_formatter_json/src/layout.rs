//! Build a flat layout until the first comment. Each closed group records
//! the index past its children and its width on a single line. On a comment,
//! transfer this prefix to the Doc builder and stream the remaining events.

use std::borrow::Cow;

use swc_next_formatter_core::{format_number, measure_text_width};
use swc_next_formatter_host::FormatContext;
use swc_next_json_parser::{Event, EventKind, Sink, Span, span_text};

use super::{DocBuilder, Formatter, Items, SyntaxOptions, has_blank_line, has_newline};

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

// A number in an array may need to resume a fill if a comment follows.
// It never has a property key.
#[derive(Clone, Copy)]
pub(super) enum Origin {
    Plain,
    Key(Span),
    Number { event: Event, comma: u32 },
}

pub(super) struct Node<'a> {
    pub origin: Origin,
    pub value: Value<'a>,
    pub width: u32,
    pub gap: Gap,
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
        self.width = self.width.saturating_add(2); // ", "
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
        let width = match group {
            Group::Object if self.has_blank => MUST_BREAK,
            Group::Object if spacing && self.items.count != 0 => self.width.saturating_add(2),
            Group::Numbers if self.has_blank => MUST_BREAK,
            Group::Array if self.items.is_matrix() => MUST_BREAK,
            _ => self.width,
        };
        (group, width)
    }
}

pub(super) struct Builder<'a, 'ctx> {
    context: FormatContext<'a, 'ctx>,
    source: &'a str,
    syntax: SyntaxOptions,
    pub nodes: Vec<Node<'a>>,
    stack: Vec<Open>,
    pending: Pending,
    previous: Option<Event>,
    pub doc: Option<DocBuilder<'a>>,
}

impl<'a, 'ctx> Builder<'a, 'ctx> {
    pub fn new(context: FormatContext<'a, 'ctx>, source: &'a str, syntax: SyntaxOptions) -> Self {
        Self {
            context,
            source,
            syntax,
            // Estimate one value per 24 bytes, bounding the initial allocation
            // for inputs dominated by a few long strings.
            nodes: Vec::with_capacity((source.len() / 24).min(8192)),
            stack: Vec::new(),
            pending: Pending::default(),
            previous: None,
            doc: None,
        }
    }

    // The parser keeps its cursor and stack. Only the consumer changes.
    #[cold]
    fn start_doc(&mut self, comment: Event) {
        let mut doc = DocBuilder::new(self.context, self.source, self.syntax);
        // Estimate one instruction per eight bytes, capping the initial allocation
        // for documents dominated by long strings or comments.
        doc.formatter
            .writer
            .reserve_instructions((self.source.len() / 8).min(4096));
        for open in &self.stack {
            self.nodes[open.index].value = Value::Group(open.group, 0);
        }
        doc.write_layout(&self.nodes);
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
        self.pending.emit(&mut doc);
        doc.event(comment);
        self.doc = Some(doc);
    }

    fn close(&mut self, kind: EventKind) {
        let open = self.stack.pop().unwrap();
        let index = open.index;
        let row = (open.items.count > 1).then_some(kind);
        // A group that must break never needs its key measured.
        let (group, mut width) = open.close(self.syntax.bracket_spacing);
        if width != MUST_BREAK
            && let Origin::Key(key) = self.nodes[index].origin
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
        let gap = self.stack.last_mut().map_or(Gap::Normal, |parent| {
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
        });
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
                origin: Origin::key(key),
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
            (
                Origin::Plain,
                span_text(self.source, (key.start..span.end).into()),
            )
        } else {
            let origin = if key.end == 0 && matches!(kind, Number | Integer) {
                Origin::Number {
                    event,
                    comma: pending.comma,
                }
            } else {
                Origin::key(key)
            };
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
                width = measure_text_width(text) as u32;
                if let Origin::Key(key) = origin {
                    width = width.saturating_add(key_width(self.source, key));
                }
                parent.width = parent.width.saturating_add(width);
            }
        }
        self.nodes.push(Node {
            origin,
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

        if let Some(doc) = &mut self.doc {
            return doc.event(event);
        }
        match event.kind {
            Key => self.pending.key = event.span,
            Colon => self.pending.colon = event.span.end,
            Comma => self.pending.comma = event.span.end,
            ArrayEnd | ObjectEnd => {
                self.pending.comma = 0;
                self.close(event.kind);
                self.previous = Some(event);
            }
            ObjectStart | ArrayStart | String | Integer | Number | True | False | Null => {
                self.value(event);
                self.previous = Some(event);
            }
            BlockComment | LineComment => self.start_doc(event),
            Invalid => unreachable!(),
        }
    }
}

impl Origin {
    fn key(span: Span) -> Self {
        if span.end == 0 {
            Self::Plain
        } else {
            Self::Key(span)
        }
    }
}

fn key_width(source: &str, key: Span) -> u32 {
    (measure_text_width(span_text(source, key)) as u32).saturating_add(2)
}

impl Pending {
    fn emit(&self, doc: &mut DocBuilder<'_>) {
        if self.comma != 0 {
            doc.event(punctuation(EventKind::Comma, self.comma));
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
    // stack so it can continue them as soon as the first comment arrives.
    fn write_layout(&mut self, nodes: &[Node<'a>]) {
        let mut frames = Vec::<Frame>::new();
        for (index, node) in nodes.iter().enumerate() {
            let parent = frames.last();
            if parent.is_some_and(|frame| frame.group == Group::Numbers) {
                let Origin::Number { event, comma } = node.origin else {
                    unreachable!()
                };
                if comma != 0 {
                    self.prefix
                        .events
                        .push(punctuation(EventKind::Comma, comma));
                }
                self.prefix.events.push(event);
                self.prefix.numbers += 1;
            } else {
                if let Some(frame) = parent {
                    self.formatter
                        .layout_separator(frame.group, frame.first == index, node.gap);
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
        if let Origin::Key(key) = node.origin {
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
