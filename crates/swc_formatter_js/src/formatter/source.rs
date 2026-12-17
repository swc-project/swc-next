//! Visual line boundaries and ECMAScript source line queries.

use std::range::Range;

use swc_next_ecma_ast::{Comment, Span};

use super::Formatter;
use crate::{FormatError, document::Writer};

const LINE_TERMINATORS: [char; 4] = ['\n', '\r', '\u{2028}', '\u{2029}'];

/// A physical source line, excluding its ECMAScript line terminator.
#[derive(Clone, Copy)]
pub(super) struct SourceLine {
    pub(super) span: Span,
    pub(super) next: u32,
}

impl SourceLine {
    pub(super) fn containing(source: &str, offset: u32, lower_bound: u32) -> Self {
        let start = source[lower_bound as usize..offset as usize]
            .rfind(LINE_TERMINATORS)
            .map_or(lower_bound, |index| {
                let terminator = lower_bound as usize + index;
                let width = if source.as_bytes()[terminator].is_ascii() {
                    1
                } else {
                    '\u{2028}'.len_utf8()
                };
                (terminator + width) as u32
            });
        Self::from_start(source, start, offset)
    }

    pub(super) fn starting_at(source: &str, start: u32) -> Self {
        Self::from_start(source, start, start)
    }

    fn from_start(source: &str, start: u32, search_start: u32) -> Self {
        let end = source[search_start as usize..]
            .find(LINE_TERMINATORS)
            .map_or(source.len(), |index| search_start as usize + index);
        let next = match source.as_bytes().get(end) {
            Some(b'\r') if source.as_bytes().get(end + 1) == Some(&b'\n') => end + 2,
            Some(b'\r' | b'\n') => end + 1,
            Some(_) => end + '\u{2028}'.len_utf8(),
            None => end,
        };
        Self {
            span: Span::new(start, end as u32),
            next: next as u32,
        }
    }
}

/// A copied keyword must stay a separate token when its neighboring syntax
/// is formatted independently and may lose a delimiter.
#[derive(Clone, Copy, Default)]
pub(super) struct SourceKeywordSpacing {
    before: bool,
    after: bool,
}

impl SourceKeywordSpacing {
    pub(super) fn new(gap: Span, keyword: Span) -> Self {
        Self {
            before: gap.start == keyword.start,
            after: gap.end == keyword.end,
        }
    }

    pub(super) fn with_copied_left(mut self, copied: bool) -> Self {
        self.before &= !copied;
        self
    }

    pub(super) fn write_before(self, writer: &mut Writer<'_>) {
        if self.before {
            writer.space();
        }
    }

    pub(super) fn write<'ast>(
        self,
        writer: &mut Writer<'ast>,
        source: impl FnOnce(&mut Writer<'ast>) -> Result<(), FormatError>,
    ) -> Result<(), FormatError> {
        self.write_before(writer);
        source(writer)?;
        if self.after {
            writer.space();
        }
        Ok(())
    }
}

pub(super) fn is_source_whitespace(character: char) -> bool {
    character.is_whitespace() || character == '\u{feff}'
}

/// TypeScript and prettier-ignore accept a BOM here, but exclude NEXT LINE.
pub(super) fn is_directive_whitespace(character: char) -> bool {
    is_source_whitespace(character) && character != '\u{85}'
}

pub(super) fn is_source_horizontal_whitespace(character: char) -> bool {
    matches!(
        character,
        '\u{0009}' | '\u{000b}' | '\u{000c}' | ' ' | '\u{00a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

// Layout uses CR/LF. Semantic source queries use the ECMAScript terminators.
#[inline]
fn layout_line_ending(source: &[u8]) -> Option<Range<usize>> {
    let start = memchr::memchr2(b'\n', b'\r', source)?;
    let end = start + 1;
    let crlf = source[start] == b'\r' && source.get(end) == Some(&b'\n');
    Some(Range {
        start,
        end: end + usize::from(crlf),
    })
}

pub(super) fn split_line(source: &str) -> (&str, Option<&str>) {
    let Some(ending) = layout_line_ending(source.as_bytes()) else {
        return (source, None);
    };
    (&source[..ending.start], Some(&source[ending.end..]))
}

pub(super) fn lines(source: &str) -> impl Iterator<Item = &str> + Clone {
    let mut remaining = Some(source);
    std::iter::from_fn(move || {
        let source = remaining?;
        let (line, rest) = split_line(source);
        remaining = rest;
        Some(line)
    })
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn layout_position_starts_line(&self, position: u32) -> bool {
        for character in self.ast.source()[..position as usize].chars().rev() {
            match character {
                '\n' | '\r' => return true,
                _ if !is_source_horizontal_whitespace(character) => return false,
                _ => {}
            }
        }
        true
    }

    pub(super) fn layout_line_starts_line(&self, position: u32) -> bool {
        self.ast.source()[..position as usize]
            .trim_end_matches([' ', '\t'])
            .ends_with(['\n', '\r'])
    }

    /// Semantic source ownership includes every ECMAScript line terminator.
    pub(super) fn source_position_starts_line(&self, position: u32) -> bool {
        let before = &self.ast.source()[..position as usize];
        for character in before.chars().rev() {
            match character {
                '\n' | '\r' | '\u{2028}' | '\u{2029}' => return true,
                _ if !is_source_whitespace(character) => return false,
                _ => {}
            }
        }
        true
    }

    pub(super) fn find_comma(&self, span: Span, comments: &[Comment]) -> Option<u32> {
        self.find_token(span, comments, ",")
    }

    /// Token spelling inside a comment never becomes syntax when its owner claims it.
    pub(super) fn find_source_token(&self, span: Span, token: &str) -> Option<u32> {
        self.find_token(span, self.source_comments_in_range(span), token)
    }

    pub(super) fn source_delimiter(&self, span: Span, token: u8) -> Option<(u32, &'ast [Comment])> {
        // A delimiter alone or beside a single space needs no comment lookup.
        match self.source(span).as_bytes() {
            [byte] | [byte, b' '] if *byte == token => return Some((span.start, &[])),
            [b' ', byte] if *byte == token => return Some((span.start + 1, &[])),
            _ => {}
        }
        let comments = self.source_comments_in_range(span);
        self.find_token_in_gaps(span, comments, |gap| memchr::memchr(token, gap))
            .map(|position| (position, comments))
    }

    pub(super) fn find_token(&self, span: Span, comments: &[Comment], token: &str) -> Option<u32> {
        if let [byte] = token.as_bytes() {
            return self.find_token_in_gaps(span, comments, |source| memchr::memchr(*byte, source));
        }
        if comments.is_empty() {
            let bytes = self.ast.source().as_bytes();
            return memchr::memmem::find(
                &bytes[span.start as usize..span.end as usize],
                token.as_bytes(),
            )
            .map(|offset| span.start + offset as u32);
        }
        let token = memchr::memmem::Finder::new(token.as_bytes());
        self.find_token_in_gaps(span, comments, |source| token.find(source))
    }

    fn find_token_in_gaps(
        &self,
        span: Span,
        comments: &[Comment],
        find: impl Fn(&[u8]) -> Option<usize>,
    ) -> Option<u32> {
        let bytes = self.ast.source().as_bytes();
        let mut start = span.start;
        for comment in comments {
            if comment.span.end <= start {
                continue;
            }
            if comment.span.start >= span.end {
                break;
            }
            if let Some(offset) = find(&bytes[start as usize..comment.span.start as usize]) {
                return Some(start + offset as u32);
            }
            start = comment.span.end;
        }
        find(&bytes[start as usize..span.end as usize]).map(|offset| start + offset as u32)
    }

    pub(super) fn source(&self, span: Span) -> &'ast str {
        &self.ast.source()[span.start as usize..span.end as usize]
    }

    pub(super) fn next_line_is_empty(&self, start: u32, end: u32) -> bool {
        let source = &self.ast.source().as_bytes()[start as usize..end as usize];
        let Some(ending) = layout_line_ending(source) else {
            return false;
        };
        source[ending.end..]
            .iter()
            .find(|byte| !matches!(byte, b' ' | b'\t'))
            .is_some_and(|byte| matches!(byte, b'\r' | b'\n'))
    }

    pub(super) fn previous_line_is_empty(&self, start: u32, end: u32) -> bool {
        let gap = self
            .source(Span::new(start, end))
            .trim_end_matches([' ', '\t']);
        let Some(previous) = gap
            .strip_suffix("\r\n")
            .or_else(|| gap.strip_suffix(['\r', '\n']))
        else {
            return false;
        };
        previous
            .trim_end_matches([' ', '\t'])
            .ends_with(['\r', '\n'])
    }

    pub(super) fn preserve_object_break(&self, opening_end: u32, first_start: u32) -> bool {
        self.options.object_wrap == crate::ObjectWrap::Preserve
            && memchr::memchr2(
                b'\n',
                b'\r',
                &self.ast.source().as_bytes()[opening_end as usize..first_start as usize],
            )
            .is_some()
    }

    /// Layout counts CR/LF independently of semantic source line boundaries.
    pub(super) fn line_breaks(&self, start: u32, end: u32) -> u8 {
        let source = &self.ast.source().as_bytes()[start as usize..end as usize];
        let Some(ending) = layout_line_ending(source) else {
            return 0;
        };
        1 + u8::from(memchr::memchr2(b'\n', b'\r', &source[ending.end..]).is_some())
    }

    /// Whether a comment starts on a new source line that visual layout
    /// would skip. The packet's caller owns its operator and delimiters.
    pub(super) fn has_source_only_comment_gap(&self, start: u32, comments: &[Comment]) -> bool {
        let mut previous = start;
        comments.iter().any(|comment| {
            let start = previous;
            previous = comment.span.end;
            self.line_breaks(start, comment.span.start) == 0
                && self.source_line_breaks(start, comment.span.start) != 0
        })
    }

    /// Syntax and tool directives retain every ECMAScript line terminator.
    pub(super) fn source_line_breaks(&self, start: u32, end: u32) -> u8 {
        let mut characters = self.source(Span::new(start, end)).chars().peekable();
        let mut count = 0;
        while let Some(character) = characters.next() {
            match character {
                '\r' => {
                    if characters.peek() == Some(&'\n') {
                        characters.next();
                    }
                }
                '\n' | '\u{2028}' | '\u{2029}' => {}
                _ => continue,
            }
            count += 1;
            if count == 2 {
                break;
            }
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::Span;
    use crate::formatter::test_support::with_first_statement;

    #[test]
    fn punctuation_outside_comments() {
        let source = "class Example { /* [ */ [key /* ] */]() {} }";
        with_first_statement(source, |formatter, _| {
            let span = Span::new(0, source.len() as u32);
            let open = source.find("[key").unwrap() as u32;
            let close = source.rfind(']').unwrap() as u32;
            let comments = formatter.ast.comments();
            for claimed in 0..=comments.len() {
                assert_eq!(formatter.find_source_token(span, "["), Some(open));
                assert_eq!(formatter.find_source_token(span, "]"), Some(close));
                if let Some(next) = comments.get(claimed..claimed + 1) {
                    formatter.comments.claim(next).unwrap();
                }
            }
        });

        let source = "const π /* = */ = () /* λ => */ => π;";
        with_first_statement(source, |formatter, _| {
            let span = Span::new(0, source.len() as u32);
            let equals = source.find("= ()").unwrap() as u32;
            let arrow = source.rfind("=>").unwrap() as u32;
            let comments = formatter.ast.comments();
            for claimed in 0..=comments.len() {
                assert_eq!(formatter.find_source_token(span, "="), Some(equals));
                assert_eq!(formatter.find_source_token(span, "=>"), Some(arrow));
                if claimed < comments.len() {
                    formatter.comments.take(1);
                }
            }
        });
    }
}
