//! Print a simple layout without constructing general document instructions.

use swc_next_formatter_core::{IndentStyle, LineEnding, PrintOptions, measure_text_width};
use swc_next_json_parser::span_text;

use crate::{
    Position,
    layout::{Comment, Edge, Gap, Group, MUST_BREAK, Node, Value},
};

struct Frame {
    group: Group,
    end: usize,
    flat: bool,
    start: u32,
}

pub(super) struct Output<'a> {
    pub text: String,
    line: String,
    line_start: usize,
    base_indent: &'a str,
    ending: LineEnding,
    // Tabs emit one byte per level but advance by the configured width.
    indent_columns: usize,
    indent_bytes: usize,
    indent_char: char,
}

fn line_ending(ending: LineEnding) -> &'static str {
    match ending {
        LineEnding::Lf => "\n",
        LineEnding::CrLf => "\r\n",
        LineEnding::Cr => "\r",
    }
}

impl<'a> Output<'a> {
    pub fn new(estimate: usize, options: PrintOptions, position: Option<Position<'a>>) -> Self {
        let eol = line_ending(options.line_ending);
        let base_indent = position.map_or("", |p| p.indent);
        let indent_columns = usize::from(options.indent_width.value());
        let (indent_bytes, indent_char) = match options.indent_style {
            IndentStyle::Space => (indent_columns, ' '),
            IndentStyle::Tab => (1, '\t'),
        };
        let capacity = estimate + if position.is_none() { eol.len() } else { 0 };
        let mut text = String::new();
        let _ = text.try_reserve_exact(capacity);
        Self {
            text,
            base_indent,
            ending: options.line_ending,
            line_start: eol.len() + base_indent.len(),
            line: String::new(),
            indent_columns,
            indent_bytes,
            indent_char,
        }
    }

    fn line_with_column(&mut self, depth: usize) -> usize {
        self.line(depth);
        self.base_indent.len() + depth * self.indent_columns
    }

    // Keep the stringify token callback small enough to inline in the parser.
    #[inline(never)]
    pub fn hard_line(&mut self, depth: usize) {
        self.line(depth);
    }

    fn line(&mut self, depth: usize) {
        let len = self.line_start + depth * self.indent_bytes;
        if self.line.len() >= len {
            // The base prefix is always complete and all added indentation is ASCII.
            self.text.push_str(self.line.get(..len).unwrap());
        } else {
            self.grow_line(len);
        }
    }

    #[cold]
    fn grow_line(&mut self, len: usize) {
        // Build the prefix only when a group actually breaks.
        if self.line.is_empty() {
            self.line.reserve(len);
            self.line.push_str(line_ending(self.ending));
            self.line.push_str(self.base_indent);
        }
        self.line
            .extend(std::iter::repeat_n(self.indent_char, len - self.line.len()));
        self.text.push_str(&self.line);
    }
}

#[inline(never)]
pub(super) fn print(
    nodes: &[Node<'_>],
    mut comments: &[Comment],
    source: &str,
    options: PrintOptions,
    spacing: bool,
    trailing: bool,
    position: Option<Position<'_>>,
) -> String {
    let eol = line_ending(options.line_ending);
    let limit = usize::from(options.line_width);
    // Budget a space or comma per value. Leave room for closing delimiters
    // after long strings, and limit the excess for dense arrays.
    let extra = nodes.len().clamp(source.len() / 64, source.len() / 12);
    let mut out = Output::new(source.len() + extra, options, position);
    // A flat group forces all descendants flat. Only the start of a group
    // and the numbers in a broken fill need an exact column.
    let mut column = position.map_or(0, |p| measure_text_width(p.prefix));
    let mut stack = Vec::<Frame>::new();
    for (index, node) in nodes.iter().enumerate() {
        let mut flat = false;
        let mut comma = false;
        let width = node.width as usize;
        if let Some(parent) = stack.last() {
            flat = parent.flat;
            let first = parent.start as usize + 1 == index;
            let end = match node.value {
                Value::Text(_) => index + 1,
                Value::Group(_, end) => end as usize,
            };
            comma = end != parent.end || trailing;
            if !first {
                out.text.push(',');
                column += 1;
            }
            if flat {
                if !first || parent.group == Group::Object && spacing {
                    out.text.push(' ');
                }
            } else if parent.group == Group::Numbers
                && !first
                && node.gap != Gap::Blank
                && column + 1 + width + usize::from(comma) <= limit
            {
                out.text.push(' ');
                column += 1;
            } else {
                if node.gap == Gap::Blank {
                    out.text.push_str(eol);
                }
                column = out.line_with_column(stack.len());
            }
        }
        while let Some(comment) = Comment::take(&mut comments, index, Edge::Item) {
            out.text
                .push_str(comment.text(source).trim_end_matches([' ', '\t']));
            if comment.blank {
                out.text.push_str(eol);
            }
            column = out.line_with_column(stack.len());
        }
        if let Some(key) = node.key() {
            out.text.push_str(span_text(source, key));
            out.text.push_str(": ");
        }
        match node.value {
            Value::Text(text) => {
                out.text.push_str(text);
                column += width;
            }
            Value::Group(group, end) => {
                let end = end as usize;
                let object = group == Group::Object;
                if end == index + 1 {
                    out.text.push_str(if object { "{}" } else { "[]" });
                } else {
                    flat |=
                        node.width != MUST_BREAK && column + width + usize::from(comma) <= limit;
                    out.text.push(if object { '{' } else { '[' });
                    stack.push(Frame {
                        group,
                        end,
                        flat,
                        start: index as u32,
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
                while let Some(comment) =
                    Comment::take(&mut comments, frame.start as usize, Edge::Close)
                {
                    if comment.blank {
                        out.text.push_str(eol);
                    }
                    out.line(stack.len() + 1);
                    out.text
                        .push_str(comment.text(source).trim_end_matches([' ', '\t']));
                }
                column = out.line_with_column(stack.len());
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
