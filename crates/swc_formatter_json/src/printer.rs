//! Print a comment-free layout without constructing general document instructions.

use swc_next_formatter_core::{IndentStyle, LineEnding, PrintOptions, measure_text_width};
use swc_next_json_parser::span_text;

use crate::{
    Position,
    layout::{Gap, Group, MUST_BREAK, Node, Origin, Value},
};

struct Frame {
    group: Group,
    end: usize,
    flat: bool,
    first: bool,
}

struct Output {
    text: String,
    // A flat group forces all descendants flat. Only the start of a group
    // and the numbers in a broken fill need an exact column.
    column: usize,
    line: String,
    line_start: usize,
    base_indent: usize,
    indent: usize,
    style: IndentStyle,
}

impl Output {
    fn line(&mut self, depth: usize) {
        let columns = depth * self.indent;
        self.column = self.base_indent + columns;
        let (unit, count) = match self.style {
            IndentStyle::Space => (' ', columns),
            IndentStyle::Tab => ('\t', depth),
        };
        let len = self.line_start + count;
        if self.line.len() < len {
            self.line
                .extend(std::iter::repeat_n(unit, len - self.line.len()));
        }
        self.text.push_str(&self.line[..len]);
    }
}

pub(super) fn print(
    nodes: &[Node<'_>],
    source: &str,
    options: PrintOptions,
    spacing: bool,
    trailing: bool,
    position: Option<Position<'_>>,
) -> String {
    let eol = match options.line_ending {
        LineEnding::Lf => "\n",
        LineEnding::CrLf => "\r\n",
        LineEnding::Cr => "\r",
    };
    let limit = usize::from(options.line_width);
    let mut line = eol.to_owned();
    if let Some(position) = position {
        line.push_str(position.indent);
    }
    let mut out = Output {
        text: String::with_capacity(source.len()),
        column: position.map_or(0, |p| measure_text_width(p.prefix)),
        base_indent: line.len() - eol.len(),
        line_start: line.len(),
        line,
        indent: usize::from(options.indent_width.value()),
        style: options.indent_style,
    };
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
        if let Origin::Key(key) = node.origin {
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
