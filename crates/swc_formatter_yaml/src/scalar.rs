use std::borrow::Cow;

use swc_next_formatter_core::Writer;
use swc_next_yaml_parser::{EventKind as Kind, Scalar, ScalarStyle, span_text};

use crate::{Formatter, Node, ProseWrap, collection::ValuePosition, split_lines};

impl<'a> Formatter<'a> {
    pub(super) fn single_line(&self, node: &Node) -> bool {
        match node.kind {
            Kind::Alias | Kind::Anchor | Kind::Tag => true,
            Kind::Scalar(scalar)
                if self.options.prose_wrap != ProseWrap::Preserve
                    && scalar.style == ScalarStyle::DoubleQuoted
                    && scalar.has_escapes
                    && escaped_break(self.text(node), self.options.prose_wrap) =>
            {
                false
            }
            Kind::Scalar(scalar) => match self.options.prose_wrap {
                ProseWrap::Preserve => !scalar.multiline,
                ProseWrap::Never => {
                    let raw = self.text(node);
                    let content = if scalar.style == ScalarStyle::Plain {
                        raw
                    } else {
                        &raw[1..raw.len() - 1]
                    };
                    !scalar.multiline
                        || !content.ends_with(['\r', '\n'])
                            && split_lines(content)
                                .all(|line| !line.trim().is_empty() && !line.ends_with('\\'))
                }
                ProseWrap::Always => !scalar.multiline && !self.text(node).contains(' '),
            },
            _ => false,
        }
    }

    pub(super) fn scalar(&self, w: &mut Writer<'a>, node: &Node, scalar: Scalar) {
        let text = self.text(node);
        // Only scalars that can wrap need a group and a width probe.
        let fixed = !scalar.multiline && self.options.prose_wrap != ProseWrap::Always;
        if fixed && scalar.style == ScalarStyle::Plain {
            w.text(text);
            return;
        }

        let (quote, content) = quoted(text, scalar, self.options.single_quote);
        if fixed {
            // Keep unchanged quotes in the same source slice as the content.
            if text.starts_with(quote) {
                w.text(text);
            } else {
                w.text(quote);
                w.text(content);
                w.text(quote);
            }
            return;
        }

        w.group(false, |w| {
            w.text(quote);
            let double = scalar.style == ScalarStyle::DoubleQuoted;
            if !scalar.multiline {
                self.paragraph(w, content, double);
            } else {
                // Source lines can be borrowed. Rewritten escapes live in a temporary string.
                match content {
                    Cow::Borrowed(raw) => {
                        self.write_flow_lines(w, raw, double, |w, line| w.text(line))
                    }
                    Cow::Owned(raw) => self.write_flow_lines(w, &raw, double, Writer::text_copied),
                }
            }
            w.text(quote);
        });
    }

    #[cold]
    fn write_flow_lines<'s>(
        &self,
        w: &mut Writer<'a>,
        text: &'s str,
        double: bool,
        write_line: impl Fn(&mut Writer<'a>, &'s str),
    ) {
        let preserve = self.options.prose_wrap == ProseWrap::Preserve;
        let mut lines = split_lines(text).enumerate().peekable();
        let mut paragraph = String::new();
        let mut join = false;
        while let Some((index, line)) = lines.next() {
            let last = lines.peek().is_none();
            let line = if index == 0 {
                line
            } else {
                line.trim_start_matches([' ', '\t'])
            };
            let line = if last {
                line
            } else {
                trim_flow_line(line, double)
            };
            if preserve {
                write_line(w, line);
                if !last {
                    scalar_break(w, line.ends_with([' ', '\t']));
                }
                continue;
            }
            if join && !line.is_empty() {
                paragraph.push(' ');
            } else if index != 0 {
                let keep_space = paragraph.ends_with([' ', '\t']);
                self.paragraph(w, std::mem::take(&mut paragraph).into(), double);
                scalar_break(w, keep_space);
            }
            paragraph.push_str(line);
            join = !line.is_empty() && !(double && ends_with_escape(line));
        }
        if !preserve {
            self.paragraph(w, paragraph.into(), double);
        }
    }

    pub(super) fn block_header(&self, node: &Node) -> &'a str {
        self.text(node).split_ascii_whitespace().next().unwrap()
    }

    pub(super) fn block_scalar(&self, w: &mut Writer<'a>, node: &Node, position: ValuePosition) {
        let Some((body, comments)) = self.tree.children(node).split_last() else {
            return;
        };
        let Kind::BlockBody(info) = body.kind else {
            return;
        };
        let header = self.block_header(node);
        let literal = header.starts_with('|');
        let digit = header.bytes().find(u8::is_ascii_digit);
        let write_header = |w: &mut Writer<'a>| {
            w.text(&header[..1]);
            if let Some(digit) = digit {
                w.text_copied(&char::from(digit).to_string());
            }
            if header.contains('+') {
                w.text("+");
            } else if header.contains('-') {
                w.text("-");
            }
            for comment in comments {
                w.space();
                self.comment(w, comment);
            }
        };
        // Only the header and its comment determine whether the pair fits.
        // Keep the body outside the group so it can be written directly.
        if matches!(position, ValuePosition::AfterColon) {
            w.indent_spaces(|w| {
                w.group(false, |w| {
                    w.line();
                    write_header(w);
                });
            });
        } else {
            write_header(w);
        }
        if body.span.is_empty() || node.span.end < body.span.start {
            return;
        }
        let write = |w: &mut Writer<'a>| {
            let mut lines = split_lines(span_text(self.source, body.span.start..node.span.end))
                .map(|line| line.get(info.content_indent as usize..).unwrap_or(""));
            w.hard_line();
            if literal || self.options.prose_wrap == ProseWrap::Preserve {
                let first = lines.next().unwrap();
                w.text(first);
                let mut empty = first.is_empty();
                for line in lines {
                    scalar_break(w, !empty);
                    w.text(line);
                    empty = line.is_empty();
                }
                return;
            }
            // Only ordinary lines fold into paragraphs. Breaks within or
            // around more-indented content are part of the decoded value.
            let foldable = |line: &str| !line.is_empty() && !line.starts_with([' ', '\t']);
            let mut lines = lines.peekable();
            while let Some(line) = lines.next() {
                if foldable(line) {
                    let mut paragraph = line.to_owned();
                    while !paragraph.ends_with([' ', '\t'])
                        && let Some(next) = lines.next_if(|next| foldable(next))
                    {
                        paragraph.push(' ');
                        paragraph.push_str(next);
                    }
                    self.paragraph(w, paragraph.into(), false);
                } else {
                    w.text(line);
                }
                if lines.peek().is_some() {
                    scalar_break(w, !line.is_empty());
                }
            }
        };
        // A scalar body is relative to the parent, even when its header
        // follows an indicator or has its own indentation digit.
        let indent = |w: &mut Writer<'a>| match digit {
            Some(n) => w.align_spaces(usize::from(n - b'0'), write),
            None => w.indent_spaces(write),
        };
        match position {
            ValuePosition::Root | ValuePosition::AfterColon | ValuePosition::AfterIndicator => {
                indent(w)
            }
            ValuePosition::Indented if digit.is_none() => write(w),
            _ => w.dedent(indent),
        }
    }

    fn paragraph(&self, w: &mut Writer<'a>, text: Cow<'a, str>, double: bool) {
        if self.options.prose_wrap != ProseWrap::Always || !text.contains(' ') {
            w.text(text);
            return;
        }
        let word = |w: &mut Writer<'a>, range: std::ops::Range<usize>| {
            w.fill_entry(|w| match &text {
                Cow::Borrowed(s) => w.text(&s[range]),
                Cow::Owned(s) => w.text_copied(&s[range]),
            });
        };
        // Only isolated interior spaces can fold. A neighboring space or
        // tab would become continuation whitespace after a break.
        w.fill(|w| {
            let mut start = 0;
            for (i, bytes) in text.as_bytes().windows(3).enumerate() {
                if bytes[1] == b' '
                    && !bytes[0].is_ascii_whitespace()
                    && !bytes[2].is_ascii_whitespace()
                    && !(double && ends_with_escape(&text[..i + 1]))
                {
                    word(w, start..i + 1);
                    w.fill_entry(Writer::line);
                    start = i + 2;
                }
            }
            word(w, start..text.len());
        });
    }
}

pub(super) fn has_closing_quote(text: &[u8], check_escape: bool) -> bool {
    let [open, body @ .., close] = text else {
        return false;
    };
    // Single quotes escape themselves. Exclude the opener even if the
    // entire scalar consists of quotes.
    let escape = if *open == b'"' { b'\\' } else { b'\'' };
    open == close && !(check_escape && odd_trailing_run(body, escape))
}

fn odd_trailing_run(mut bytes: &[u8], byte: u8) -> bool {
    // Removing complete pairs preserves the parity of the run.
    while let Some((rest, chunk)) = bytes.split_last_chunk::<8>()
        && chunk == &[byte; 8]
    {
        bytes = rest;
    }
    bytes.iter().rev().take_while(|&&b| b == byte).count() % 2 == 1
}

fn ends_with_escape(text: &str) -> bool {
    odd_trailing_run(text.as_bytes(), b'\\')
}

fn trim_flow_line(line: &str, double: bool) -> &str {
    let trimmed = line.trim_end_matches([' ', '\t']);
    if double && trimmed.len() < line.len() && ends_with_escape(trimmed) {
        &line[..trimmed.len() + 1]
    } else {
        trimmed
    }
}

// For layout, only decoded line feeds and (when wrapping) spaces matter.
// Consume whole escapes so that a literal backslash before 'n' stays literal.
fn escaped_break(text: &str, wrap: ProseWrap) -> bool {
    let mut chars = text.chars();
    while chars.any(|c| c == '\\') {
        let digits = match chars.next() {
            Some('n') => return true,
            Some('x') => 2,
            Some('u') => 4,
            Some('U') => 8,
            _ => continue,
        };
        let Some(hex) = chars.as_str().get(..digits) else {
            break;
        };
        if let Ok(value) = u32::from_str_radix(hex, 16)
            && (value == u32::from('\n') || wrap == ProseWrap::Always && value == u32::from(' '))
        {
            return true;
        }
        chars.nth(digits - 1);
    }
    false
}

// Preserve trailing whitespace on nonempty block lines and escaped flow lines.
fn scalar_break(w: &mut Writer<'_>, preserve_space: bool) {
    if preserve_space {
        w.literal_line_with_indent();
    } else {
        w.hard_line();
    }
}

fn quoted(text: &str, scalar: Scalar, single: bool) -> (&'static str, Cow<'_, str>) {
    if scalar.style == ScalarStyle::Plain {
        return ("", text.into());
    }
    let raw = &text[1..text.len() - 1];
    // Only escapes can introduce the original delimiter into the body.
    if scalar.style == ScalarStyle::SingleQuoted {
        if (!scalar.has_escapes && single) || memchr::memchr2(b'"', b'\\', raw.as_bytes()).is_some()
        {
            return ("'", raw.into());
        }
        if scalar.has_escapes {
            return ("\"", raw.replace("''", "'").into());
        }
        return ("\"", raw.into());
    }
    if !scalar.has_escapes {
        let quote = if single && !raw.contains('\'') {
            "'"
        } else {
            "\""
        };
        return (quote, raw.into());
    }
    if raw
        .as_bytes()
        .windows(2)
        .any(|p| p[0] == b'\\' && p[1] != b'"')
    {
        return ("\"", raw.into());
    }
    ("'", raw.replace("\\\"", "\"").replace('\'', "''").into())
}
