//! Each number and its comma form one fill entry. Only the spaces between
//! entries may wrap, and a source blank line starts a new run.

use swc_next_formatter_core::{ConditionTarget, Writer};
use swc_next_json_parser::{Event, EventKind::*, span_text};

use super::{
    Formatter, ends_line_after, gap, has_blank_line, has_newline, ignore::is_directive,
    write_token_text,
};

#[derive(Default)]
pub(super) struct NumericPrefix {
    pub(super) events: Vec<Event>,
    pub(super) numbers: usize,
}

impl NumericPrefix {
    pub(super) fn try_push(&mut self, source: &str, event: Event) -> bool {
        match event.kind {
            Integer | Number => self.numbers += 1,
            // A trailing line comment requires ordinary per-item layout.
            LineComment if self.numbers > 0 => {
                let previous = last_content(&self.events).unwrap();
                if !has_newline(gap(source, previous, event)) {
                    return false;
                }
            }
            Comma | BlockComment | LineComment => {}
            _ => return false,
        }
        self.events.push(event);
        true
    }
}

// Input commas can move or disappear. Classify comments relative to the
// number or comment that will precede them in the output.
fn last_content(events: &[Event]) -> Option<Event> {
    events.iter().rev().copied().find(|e| e.kind != Comma)
}

impl Formatter<'_> {
    pub(super) fn numeric_array(&mut self, events: &[Event], count: usize) {
        let source = self.source;
        let array = self.scopes.last_mut().unwrap();
        array.items.count = count;
        // A fill entry can stay flat even when the array has broken.
        let group = self
            .options
            .trailing_commas
            .then(|| self.writer.name_open_group(&array.group));
        self.writer.soft_line();
        let (mut leading, mut events) = split_before_number(events);
        let (last, trailing) = self.writer.fill(|writer| {
            loop {
                let number = events[0];
                let (last, inline, rest) = match &events[1..] {
                    // Without comments the gap starts just after the comma.
                    [comma, value, ..]
                        if comma.kind == Comma && matches!(value.kind, Integer | Number) =>
                    {
                        events = &events[2..];
                        (*comma, &[][..], &[][..])
                    }
                    tail => {
                        let (between, remaining) = split_before_number(tail);
                        events = remaining;
                        let (inline, rest) =
                            split_comments(source, number, between, events.first().copied());
                        (inline.last().copied().unwrap_or(number), inline, rest)
                    }
                };
                writer.fill_entry(|writer| {
                    if !leading.is_empty() && write_leading(writer, source, leading, number) {
                        writer.text(span_text(source, number.span));
                    } else {
                        write_token_text(writer, source, number);
                    }
                    for &comment in inline {
                        if comment.kind == BlockComment {
                            writer.space();
                            write_token_text(writer, source, comment);
                        }
                    }
                    if !events.is_empty() {
                        writer.text(",");
                    } else if let Some(group) = group {
                        writer.if_break_for(ConditionTarget::Group(group), ",");
                    }
                });
                let Some(&next) = events.first() else {
                    return (last_content(inline).unwrap_or(number), rest);
                };
                writer.fill_entry(|writer| write_separator(writer, source, last, rest, next));
                leading = rest;
            }
        });
        self.previous = Some(last);
        for &comment in trailing {
            if comment.kind != Comma {
                self.token(comment);
            }
        }
    }
}

fn split_before_number(events: &[Event]) -> (&[Event], &[Event]) {
    let index = events
        .iter()
        .position(|e| matches!(e.kind, Integer | Number))
        .unwrap_or(events.len());
    events.split_at(index)
}

#[inline]
fn write_separator(
    writer: &mut Writer<'_>,
    source: &str,
    last: Event,
    leading: &[Event],
    next: Event,
) {
    // A blank line requires at least two bytes in the gap.
    if leading.is_empty() && next.span.start - last.span.end < 2 {
        return writer.line();
    }
    let first = leading.first().copied().unwrap_or(next);
    let before = gap(source, last, first);
    // A standalone block would attach to the preceding number on the
    // next pass if it moved to the end of that number's line.
    let standalone_block =
        first.kind == BlockComment && has_newline(before) && has_newline(gap(source, first, next));
    if has_blank_line(before) {
        writer.hard_line();
        writer.hard_line();
    } else if standalone_block || leading.iter().any(|comment| comment.kind == LineComment) {
        writer.hard_line();
    } else {
        writer.line();
    }
}

fn write_leading<'a>(
    writer: &mut Writer<'a>,
    source: &'a str,
    leading: &[Event],
    number: Event,
) -> bool {
    let mut ignore = false;
    let mut comments = leading
        .iter()
        .copied()
        .filter(|event| event.kind != Comma)
        .peekable();
    while let Some(comment) = comments.next() {
        ignore |= is_directive(source, comment);
        write_token_text(writer, source, comment);
        let following = comments.peek().copied().unwrap_or(number);
        let after = gap(source, comment, following);
        if has_newline(after)
            && !(comment.kind == BlockComment && ends_line_after(source, comment, '['))
        {
            writer.hard_line();
            if has_blank_line(after) {
                writer.hard_line();
            }
        } else {
            writer.space();
        }
    }
    ignore
}

/// Split the comments around a comma. Inline blocks up to the end of a
/// line belong to the preceding number. Blocks on the next number's line
/// stay with that number if the comma came first.
fn split_comments<'a>(
    source: &str,
    number: Event,
    between: &'a [Event],
    next: Option<Event>,
) -> (&'a [Event], &'a [Event]) {
    let mut previous = number;
    let mut comma = None;
    for (i, &event) in between.iter().enumerate() {
        if event.kind == Comma {
            comma = Some(i);
        } else if event.kind == LineComment || has_newline(gap(source, previous, event)) {
            return between.split_at(i);
        }
        previous = event;
    }
    if let (Some(i), Some(next)) = (comma, next)
        && !has_newline(gap(source, previous, next))
    {
        return between.split_at(i + 1);
    }
    (between, &[])
}
