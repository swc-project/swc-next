//! Print a simple layout without constructing general document instructions.

use swc_next_formatter_core::{IndentStyle, LineEnding, PrintOptions, measure_text_width};
use swc_next_json_parser::span_text;

use crate::{
    Position,
    layout::{Gap, Group, LeadingComment, MUST_BREAK, Node, Value},
};

struct Frame {
    group: Group,
    end: usize,
    flat: bool,
    first: bool,
}

pub(super) struct Output<'a> {
    pub text: String,
    // A flat group forces all descendants flat. Only the start of a group
    // and the numbers in a broken fill need an exact column.
    column: usize,
    line: String,
    line_start: usize,
    base_indent: &'a str,
    ending: LineEnding,
    indent: usize,
    style: IndentStyle,
}

fn line_ending(ending: LineEnding) -> &'static str {
    match ending {
        LineEnding::Lf => "\n",
        LineEnding::CrLf => "\r\n",
        LineEnding::Cr => "\r",
    }
}

impl<'a> Output<'a> {
    pub fn new(source_len: usize, options: PrintOptions, position: Option<Position<'a>>) -> Self {
        let eol = line_ending(options.line_ending);
        let base_indent = position.map_or("", |p| p.indent);
        let capacity = source_len + if position.is_none() { eol.len() } else { 0 };
        Self {
            text: String::with_capacity(capacity),
            column: position.map_or(0, |p| measure_text_width(p.prefix)),
            base_indent,
            ending: options.line_ending,
            line_start: eol.len() + base_indent.len(),
            line: String::new(),
            indent: usize::from(options.indent_width.value()),
            style: options.indent_style,
        }
    }

    pub fn line(&mut self, depth: usize) {
        let columns = depth * self.indent;
        self.column = self.base_indent.len() + columns;
        let (unit, count) = match self.style {
            IndentStyle::Space => (' ', columns),
            IndentStyle::Tab => ('\t', depth),
        };
        let len = self.line_start + count;
        if self.line.len() >= len {
            // The base prefix is always complete and all added indentation is ASCII.
            self.text.push_str(self.line.get(..len).unwrap());
        } else {
            self.grow_line(unit, len);
        }
    }

    #[cold]
    fn grow_line(&mut self, unit: char, len: usize) {
        // Build the prefix only when a group actually breaks.
        if self.line.is_empty() {
            self.line.reserve(len);
            self.line.push_str(line_ending(self.ending));
            self.line.push_str(self.base_indent);
        }
        self.line
            .extend(std::iter::repeat_n(unit, len - self.line.len()));
        self.text.push_str(&self.line);
    }
}

#[inline(never)]
pub(super) fn print(
    nodes: &[Node<'_>],
    mut leading: &[LeadingComment],
    source: &str,
    options: PrintOptions,
    spacing: bool,
    trailing: bool,
    position: Option<Position<'_>>,
) -> String {
    let eol = line_ending(options.line_ending);
    let limit = usize::from(options.line_width);
    let mut out = Output::new(source.len(), options, position);
    let mut stack = Vec::<Frame>::new();
    for (index, node) in nodes.iter().enumerate() {
        let mut flat = false;
        let mut comma = false;
        let width = node.width as usize;
        if let Some(parent) = stack.last_mut() {
            flat = parent.flat;
            let first = std::mem::take(&mut parent.first);
            let end = match node.value {
                Value::Text(_) => index + 1,
                Value::Group(_, end) => end as usize,
            };
            comma = end != parent.end || trailing;
            if !first {
                out.text.push(',');
                out.column += 1;
            }
            if flat {
                if !first || parent.group == Group::Object && spacing {
                    out.text.push(' ');
                }
            } else if parent.group == Group::Numbers
                && !first
                && node.gap != Gap::Blank
                && out.column + 1 + width + usize::from(comma) <= limit
            {
                out.text.push(' ');
                out.column += 1;
            } else {
                if node.gap == Gap::Blank {
                    out.text.push_str(eol);
                }
                out.line(stack.len());
            }
        }
        while let Some((text, blank_after)) = LeadingComment::take(&mut leading, index, source) {
            out.text.push_str(text.trim_end_matches([' ', '\t']));
            if blank_after {
                out.text.push_str(eol);
            }
            out.line(stack.len());
        }
        if let Some(key) = node.key() {
            out.text.push_str(span_text(source, key));
            out.text.push_str(": ");
        }
        match node.value {
            Value::Text(text) => {
                out.text.push_str(text);
                out.column += width;
            }
            Value::Group(group, end) => {
                let end = end as usize;
                let object = group == Group::Object;
                if end == index + 1 {
                    out.text.push_str(if object { "{}" } else { "[]" });
                } else {
                    flat |= node.width != MUST_BREAK
                        && out.column + width + usize::from(comma) <= limit;
                    out.text.push(if object { '{' } else { '[' });
                    stack.push(Frame {
                        group,
                        end,
                        flat,
                        first: true,
                    });
                }
            }
        }
        while stack.last().is_some_and(|frame| frame.end == index + 1) {
            let frame = stack.pop().unwrap();
            let object = frame.group == Group::Object;
            if !frame.flat {
                if trailing {
                    out.text.push(',');
                }
                out.line(stack.len());
            } else if object && spacing {
                out.text.push(' ');
            }
            out.text.push(if object { '}' } else { ']' });
        }
    }
    if position.is_none() {
        out.text.push_str(eol);
    }
    out.text
}
