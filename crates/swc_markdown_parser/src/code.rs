//! Source-backed block and inline code. Only callers requesting a value
//! need to project container lines or normalize line endings.
use std::{borrow::Cow, range::Range};

use crate::{Dialect, Fence, SourceLine, SourceLines, Span, source, span_text};

/// Body lines stripped of enclosing prefixes and code indentation.
#[derive(Debug, Clone)]
pub struct CodeSource {
    pub lines: SourceLines,
    /// Physical position of an empty body.
    pub empty_origin: u32,
}

impl AsRef<CodeSource> for Fence {
    fn as_ref(&self) -> &CodeSource {
        &self.code
    }
}

impl AsRef<CodeSource> for CodeSource {
    fn as_ref(&self) -> &CodeSource {
        self
    }
}

impl CodeSource {
    /// Original contiguous code, including its physical final terminator, suitable for borrowing.
    /// Container-prefix gaps and partially consumed tabs require mapping instead.
    pub fn contiguous_range(&self) -> Option<Span> {
        let start = self.lines.first()?.content.start;
        let mut end = start;
        for line in &self.lines {
            if line.virtual_spaces != 0 || line.content.start != end {
                return None;
            }
            end = line.ending().end;
        }
        (start < end).then_some(Span { start, end })
    }

    /// Logical lines joined by LF, excluding the last physical terminator.
    pub fn value<'a>(&self, source: &'a str) -> Cow<'a, str> {
        self.text(source, false)
    }

    /// Complete input for an embedded language, including a final LF if present.
    pub fn document<'a>(&self, source: &'a str) -> Cow<'a, str> {
        self.text(source, true)
    }

    fn text<'a>(&self, source: &'a str, document: bool) -> Cow<'a, str> {
        let Some(last) = self.lines.last() else {
            return Cow::Borrowed("");
        };
        let terminated = document && !last.ending().is_empty();
        if let Some(mut span) = source::contiguous_content(source, &self.lines) {
            if !terminated {
                return Cow::Borrowed(span_text(source, span));
            }
            if span.end + 1 == last.ending().end && source.as_bytes()[span.end as usize] == b'\n' {
                span.end += 1;
                return Cow::Borrowed(span_text(source, span));
            }
        }
        let mut text = String::with_capacity(
            (last.content.end - self.lines[0].content.start) as usize + usize::from(terminated),
        );
        for (i, line) in self.lines.iter().enumerate() {
            if i != 0 {
                text.push('\n');
            }
            line.append(source, &mut text);
        }
        if terminated {
            text.push('\n');
        }
        Cow::Owned(text)
    }

    /// Build the normalized value and its byte index for repeated source lookups.
    pub fn mapped<'a>(&'a self, source: &'a str) -> MappedCode<'a> {
        let value = self.value(source);
        let mut line_starts = smallvec::SmallVec::with_capacity(self.lines.len());
        let mut offset = 0;
        for line in &self.lines {
            line_starts.push(offset);
            offset += usize::from(line.virtual_spaces) + line.content_len() + 1;
        }
        MappedCode {
            code: self,
            value,
            line_starts,
        }
    }
}

/// A code value with a mapping from normalized offsets to the original source.
#[derive(Debug)]
pub struct MappedCode<'a> {
    pub value: Cow<'a, str>,
    code: &'a CodeSource,
    line_starts: smallvec::SmallVec<[usize; 4]>,
}

impl MappedCode<'_> {
    /// Translate a cooked UTF-8 byte offset to the original file. Residual spaces map to their tab.
    pub fn source_offset(&self, offset: usize) -> Option<u32> {
        if !self.value.is_char_boundary(offset) || offset > self.value.len() {
            return None;
        }
        if self.code.lines.is_empty() {
            return Some(self.code.empty_origin);
        }
        let index = self.line_starts.partition_point(|&n| n <= offset) - 1;
        let within = offset - self.line_starts[index];
        let line = self.code.lines[index];
        let spaces = usize::from(line.virtual_spaces);
        Some(if within < spaces {
            line.content.start - 1
        } else {
            line.content.start + (within - spaces) as u32
        })
    }

    /// Map a byte range in [`Self::value`] to spans in the original source.
    /// Offsets in the normalized buffer can grow when tabs expand to spaces.
    /// A logical LF selects the complete original line ending. Any residual spaces select their tab.
    pub fn source_fragments(&self, range: impl Into<Range<usize>>) -> Option<Vec<Span>> {
        let range = range.into();
        if range.start > range.end
            || !self.value.is_char_boundary(range.end)
            || range.end > self.value.len()
        {
            return None;
        }
        let start = self.source_offset(range.start)?;
        if range.is_empty() {
            return Some(vec![Span::from(start..start)]);
        }
        let first = self.line_starts.partition_point(|&n| n <= range.start) - 1;
        let mut spans = Vec::new();
        for i in first..self.code.lines.len() {
            let base = self.line_starts[i];
            if base >= range.end {
                break;
            }
            let line = self.code.lines[i];
            let virtual_end = base + usize::from(line.virtual_spaces);
            let content_end = virtual_end + line.content_len();
            let from = if line.virtual_spaces != 0 && range.start < virtual_end {
                line.content.start - 1
            } else {
                line.content.start + range.start.saturating_sub(virtual_end) as u32
            };
            let to = if range.end > content_end {
                line.ending().end
            } else {
                line.content.start + range.end.saturating_sub(virtual_end) as u32
            };
            if from < to {
                spans.push(Span::from(from..to));
            }
        }
        Some(spans)
    }
}

/// Delimiters and decoding context of an inline code span.
#[derive(Debug, Clone, Copy)]
pub struct CodeSpan {
    /// Byte length of each bounding backtick run.
    pub width: u32,
    pub(crate) table_cell: bool,
    pub(crate) dialect: Dialect,
}

impl CodeSpan {
    /// Decode the complete inline span using the enclosing block's logical lines.
    pub fn value<'a>(self, source: &'a str, span: Span, lines: &[SourceLine]) -> Cow<'a, str> {
        let body = Span::from(span.start + self.width..span.end - self.width);
        let raw = span_text(source, body);
        if memchr::memchr2(b'\n', b'\r', raw.as_bytes()).is_none() {
            let text = unpad(raw);
            return if self.table_cell && text.contains('|') {
                Cow::Owned(text.replace(r"\|", "|"))
            } else {
                Cow::Borrowed(text)
            };
        }

        // Reproduce the paragraph projection before normalizing line endings.
        // MDX and lazy lines retain the original continuation indentation.
        let first = lines.partition_point(|line| line.ending().end <= body.start);
        let mut text = String::with_capacity(raw.len());
        for &line in lines[first..].iter().take_while(|l| l.raw.start < body.end) {
            let line =
                if self.dialect == Dialect::Markdown && !line.lazy && line.raw.start > body.start {
                    line.strip(source, usize::MAX)
                } else {
                    line
                };
            if let Some(part) = line.clipped(body) {
                part.append(source, &mut text);
                if !part.ending().is_empty() {
                    text.push(' ');
                }
            }
        }
        if unpad(&text).len() != text.len() {
            text.pop();
            text.remove(0);
        }
        Cow::Owned(text)
    }
}

fn unpad(text: &str) -> &str {
    if text.starts_with(' ') && text.ends_with(' ') && text.bytes().any(|b| b != b' ') {
        &text[1..text.len() - 1]
    } else {
        text
    }
}
