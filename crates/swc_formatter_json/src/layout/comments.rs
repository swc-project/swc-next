//! Keep comments with fixed placement in the direct layout. Hand the
//! remaining events to the Doc builder as soon as placement depends on them.

use swc_next_formatter_core::measure_text_width;
use swc_next_json_parser::{Event, EventKind, Span, span_text};

use super::{Builder, Group, MUST_BREAK, Value};
use crate::{
    ends_line, ends_line_after, gap, has_blank_line, has_newline, ignore::is_directive,
    is_verbatim_scalar,
};

// A standalone comment precedes the next item or a closing delimiter.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Edge {
    Item,
    Close,
}

pub(crate) struct Comment {
    node: u32,
    span: Span,
    kind: EventKind,
    edge: Edge,
    // Keep a blank line after an item comment, before a closing comment.
    pub blank: bool,
}

impl Comment {
    pub fn take<'a>(comments: &mut &'a [Self], node: usize, edge: Edge) -> Option<&'a Self> {
        let (comment, rest) = comments.split_first()?;
        if comment.node as usize != node || comment.edge != edge {
            return None;
        }
        *comments = rest;
        Some(comment)
    }

    pub fn text<'a>(&self, source: &'a str) -> &'a str {
        span_text(source, self.span)
    }

    pub(super) fn event(&self) -> Event {
        Event {
            kind: self.kind,
            span: self.span,
        }
    }
}

impl Builder<'_, '_> {
    pub(super) fn has_pending_comments(&self) -> bool {
        self.comments
            .last()
            .is_some_and(|comment| comment.node as usize == self.nodes.len())
    }

    // The first comment can start a document or container. Between items it
    // must follow a comma and a line break. A numeric prefix still needs
    // the fill builder to decide where its comments go.
    fn can_lead(&self, event: Event) -> bool {
        use EventKind::*;

        if self.pending.key.end != 0 || is_directive(self.source, event) {
            return false;
        }
        let Some(previous) = self.previous else {
            return true;
        };
        if previous.kind == ArrayStart {
            // A leading comment on a number belongs inside its fill entry.
            // Check only the next byte here to keep ordinary values untouched.
            let tail = self.source.as_bytes()[event.span.end as usize..].trim_ascii_start();
            return !matches!(tail.first(), Some(b'-' | b'0'..=b'9'));
        }
        if previous.kind == ObjectStart || self.has_pending_comments() {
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
    pub(super) fn comment(&mut self, event: Event) {
        if event.kind == EventKind::BlockComment {
            let raw = span_text(self.source, event.span);
            if memchr::memchr2(b'\n', b'\r', raw.as_bytes()).is_some() {
                return self.doc_event(event);
            }
            if self.join_inline(event, raw) {
                return;
            }
            // A block immediately after '[' can share a line with the item.
            if !ends_line(self.source, event) || ends_line_after(self.source, event, '[') {
                return self.doc_event(event);
            }
        }
        if !self.can_lead(event) {
            return self.doc_event(event);
        }
        if let Some(parent) = self.stack.last_mut() {
            parent.width = MUST_BREAK;
        }
        self.comments.push(Comment {
            node: self.nodes.len() as u32,
            span: event.span,
            kind: event.kind,
            edge: Edge::Item,
            blank: has_blank_line(&self.source.as_bytes()[event.span.end as usize..]),
        });
    }

    // Single-line blocks before a delimiter belong to the preceding value.
    // Join only text borrowed unchanged, possibly including a property key.
    fn join_inline(&mut self, event: Event, raw: &str) -> bool {
        let (Some(previous), Some(parent), Some(node)) = (
            &mut self.previous,
            self.stack.last_mut(),
            self.nodes.last_mut(),
        ) else {
            return false;
        };
        if self.pending.comma != 0
            || self.pending.key.end != 0
            || parent.group == Group::Numbers
            || !is_verbatim_scalar(previous.kind)
            || gap(self.source, *previous, event) != b" "
        {
            return false;
        }
        // A displaced comma needs the Doc builder to locate blank lines.
        let rest = &self.source[event.span.end as usize..];
        if !rest.starts_with(',') && !rest.trim_ascii_start().starts_with(['}', ']']) {
            return false;
        }
        let Value::Text(text) = &mut node.value else {
            return false;
        };
        let start = previous.span.end as usize - text.len();
        *text = &self.source[start..event.span.end as usize];
        previous.span.end = event.span.end;
        if parent.width != MUST_BREAK {
            let added = 1 + measure_text_width(raw) as u32;
            node.width = node.width.saturating_add(added);
            parent.width = parent.width.saturating_add(added);
        }
        true
    }

    // Anchor comments before a closing delimiter to its opener since
    // nested groups can end at the same node.
    #[cold]
    pub(super) fn close_comments(&mut self) {
        let end = self.nodes.len() as u32;
        let group = self.stack.last().unwrap().index as u32;
        let first = self
            .comments
            .iter()
            .rposition(|c| c.node != end)
            .map_or(0, |i| i + 1);
        let comments = &mut self.comments[first..];
        // The separator is now printed before each comment. The final
        // comment and closing delimiter always share a single line break.
        let mut blank = has_blank_line(
            &self.source.as_bytes()[self.pending.comma as usize..comments[0].span.start as usize],
        );
        for comment in comments {
            comment.node = group;
            comment.edge = Edge::Close;
            std::mem::swap(&mut comment.blank, &mut blank);
        }
    }
}
