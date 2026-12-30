use swc_next_formatter_core::{GroupScope, IndentScope, Writer};
use swc_next_toml_parser::{KeyStyle, ScalarKind, Span, TokenKind as K, span_text};

use crate::{
    CommentStyle, DateTimeDelimiter, QuoteStyle, SyntaxOptions,
    syntax::{Comma, Token},
};

pub(super) struct Formatter<'a> {
    writer: Writer<'a>,
    source: &'a str,
    pub(super) options: SyntaxOptions,
    requested: Option<Span>,
    written: Option<Span>,
    blank_line: bool,
    pending_comments: Option<Span>,
    header: Vec<&'a str>,
    ignore_next: bool,
    stack: Vec<Collection>,
}

struct Collection {
    spaced: bool,
    // Fixed 1.0 table separators must not inherit wrapping or trailing
    // commas from the enclosing group. Nested values still group normally.
    scopes: Option<(GroupScope, IndentScope)>,
}

impl Collection {
    fn separator(&self, writer: &mut Writer, edge: bool) {
        if edge && !self.spaced {
            if self.scopes.is_some() {
                writer.soft_line();
            }
        } else if self.scopes.is_none() {
            writer.space();
        } else {
            writer.line();
        }
    }
}

impl<'a> Formatter<'a> {
    pub fn new(
        writer: Writer<'a>,
        source: &'a str,
        options: SyntaxOptions,
        requested: Option<Span>,
    ) -> Self {
        Self {
            writer,
            source,
            options,
            requested,
            written: None,
            blank_line: false,
            pending_comments: None,
            header: Vec::new(),
            ignore_next: false,
            stack: Vec::new(),
        }
    }

    pub fn finish(mut self) -> (Writer<'a>, Option<Span>) {
        self.flush_comments();
        (self.writer, self.written)
    }

    pub fn entry(&mut self, tokens: &[Token], span: Span) {
        let Some(first) = tokens.first() else {
            self.flush_comments();
            self.blank_line = true;
            return;
        };
        let comment = first.kind == K::Comment;
        let ignored = !comment && std::mem::take(&mut self.ignore_next);
        if comment && span_text(self.source, first.span)[1..].trim() == "prettier-ignore" {
            self.ignore_next = true;
        }
        let last = tokens.last().unwrap();
        if let Some(requested) = self.requested
            && (last.span.end <= requested.start || first.span.start >= requested.end)
        {
            return;
        }
        if self.options.separate_tables {
            self.blank_line |= self.table_break(tokens);
            if comment {
                // A contiguous run may introduce the next table. Keep only its
                // source span until we know where to put the separator.
                self.pending_comments.get_or_insert(span).end = span.end;
                return;
            }
            self.flush_comments();
        }
        self.start_entry(span);
        if ignored {
            self.writer.literal_text(span_text(self.source, span));
        } else {
            self.write(tokens);
        }
    }

    fn flush_comments(&mut self) {
        let Some(span) = self.pending_comments.take() else {
            return;
        };
        self.start_entry(span);
        for (index, line) in span_text(self.source, span).lines().enumerate() {
            if index != 0 {
                self.writer.hard_line();
            }
            comment(
                &mut self.writer,
                line.trim_start_matches([' ', '\t']),
                self.options.comment_style,
            );
        }
    }

    fn start_entry(&mut self, span: Span) {
        if let Some(written) = &mut self.written {
            self.writer.hard_line();
            if self.blank_line {
                self.writer.hard_line();
            }
            written.end = span.end;
        } else {
            self.written = Some(span);
        }
        self.blank_line = false;
    }

    fn table_break(&mut self, tokens: &[Token]) -> bool {
        if tokens[0].kind != K::HeaderOpen {
            self.header.clear();
            return false;
        }
        // Compare individual segments so a quoted dot stays part of its key.
        let keys = tokens.iter().filter_map(|token| {
            let K::Key { style, .. } = token.kind else {
                return None;
            };
            let text = span_text(self.source, token.span);
            Some(if style == KeyStyle::Bare {
                text
            } else {
                &text[1..text.len() - 1]
            })
        });
        let mut path = keys.clone();
        let child = !self.header.is_empty()
            && self
                .header
                .iter()
                .copied()
                .eq(path.by_ref().take(self.header.len()))
            && path.next().is_some();
        self.header.clear();
        self.header.extend(keys);
        !child
    }

    fn verbatim_scalar(&self, kind: K) -> bool {
        match kind {
            K::Scalar(ScalarKind::BasicString) => self.options.quote_style != QuoteStyle::Single,
            K::Scalar(ScalarKind::LiteralString) => self.options.quote_style != QuoteStyle::Double,
            K::Scalar(ScalarKind::LocalDateTime | ScalarKind::OffsetDateTime) => {
                self.options.date_time_delimiter == DateTimeDelimiter::Preserve
            }
            K::Scalar(ScalarKind::MultilineBasicString | ScalarKind::MultilineLiteralString) => {
                false
            }
            K::Scalar(_) => true,
            _ => false,
        }
    }

    // Borrow adjacent bare key segments, the separator and an unchanged scalar
    // as one slice. The caller needs the last token for commas and line breaks.
    fn key(&mut self, mut last: Token, style: KeyStyle, rest: &mut &[Token]) -> Token {
        let start = last.span.start;
        if style == KeyStyle::Bare {
            // The parser validated the dot, so a one-byte gap excludes spaces.
            while let [part, tail @ ..] = *rest
                && matches!(
                    part.kind,
                    K::Key {
                        style: KeyStyle::Bare,
                        ..
                    }
                )
                && part.span.start == last.span.end + 1
            {
                last = *part;
                *rest = tail;
            }
            if let [next, tail @ ..] = *rest
                && &self.source.as_bytes()[last.span.end as usize..next.span.start as usize]
                    == b" = "
            {
                let end = if self.verbatim_scalar(next.kind) {
                    last = *next;
                    *rest = tail;
                    next.span.end
                } else {
                    next.span.start
                };
                self.writer.text(span_text(self.source, start..end));
                return last;
            }
            self.writer
                .text(span_text(self.source, start..last.span.end));
        } else {
            self.quoted(span_text(self.source, last.span));
        }
        match rest.first().map(|t| t.kind) {
            Some(K::Key { .. }) => self.writer.text("."),
            Some(K::HeaderClose) | None => {}
            _ => self.writer.text(" = "),
        }
        last
    }

    fn write(&mut self, mut tokens: &[Token]) {
        let mut previous = None;
        while let [first, rest @ ..] = tokens {
            let mut token = *first;
            tokens = rest;
            let text = span_text(self.source, token.span);
            let close = matches!(token.kind, K::RBracket | K::RBrace);
            if close {
                self.close(text, previous, token.lines_before);
            } else if token.kind == K::Comment && previous.is_some() && token.lines_before == 0 {
                self.writer.line_suffix(|w| {
                    for _ in 0..self.options.trailing_comment_spaces {
                        w.space();
                    }
                    comment(w, text, self.options.comment_style);
                });
            } else {
                self.before(previous, token.lines_before);
                match token.kind {
                    K::LBracket | K::LBrace => self.open(token, text),
                    K::Key { style, .. } => token = self.key(token, style, &mut tokens),
                    K::Scalar(ScalarKind::BasicString | ScalarKind::LiteralString) => {
                        self.quoted(text);
                    }
                    K::Scalar(
                        ScalarKind::MultilineBasicString | ScalarKind::MultilineLiteralString,
                    ) => {
                        self.writer.literal_text(text);
                    }
                    K::Scalar(ScalarKind::LocalDateTime | ScalarKind::OffsetDateTime) => {
                        self.date_time(text);
                    }
                    K::Comment => comment(&mut self.writer, text, self.options.comment_style),
                    _ => self.writer.text(text),
                }
            }
            match token.comma {
                Comma::None => {}
                Comma::Always => self.writer.text(","),
                Comma::IfBreak => self.writer.if_break(","),
            }
            previous = Some(token.kind);
        }
        debug_assert!(self.stack.is_empty());
    }

    fn date_time(&mut self, text: &'a str) {
        let delimiter = match self.options.date_time_delimiter {
            DateTimeDelimiter::Preserve => return self.writer.text(text),
            DateTimeDelimiter::T => "T",
            DateTimeDelimiter::Space => " ",
        };
        self.writer.text(&text[..10]);
        self.writer.text(delimiter);
        self.writer.text(&text[11..]);
    }

    fn quoted(&mut self, text: &'a str) {
        let quote = match self.options.quote_style {
            QuoteStyle::Single if text.starts_with('"') => "'",
            QuoteStyle::Double if text.starts_with('\'') => "\"",
            _ => return self.writer.text(text),
        };
        let content = &text[1..text.len() - 1];
        // A backslash is literal in single quotes and starts an escape in double quotes.
        if content.contains('\\') || content.contains(quote) {
            return self.writer.text(text);
        }
        self.writer.text(quote);
        self.writer.text(content);
        self.writer.text(quote);
    }

    fn open(&mut self, token: Token, text: &'a str) {
        let group = token
            .group
            .map(|request| self.writer.begin_group(request, None));
        self.writer.text(text);
        self.stack.push(Collection {
            spaced: token.kind == K::LBrace && self.options.bracket_spacing,
            scopes: group.map(|group| (group, self.writer.begin_indent())),
        });
    }

    fn before(&mut self, previous: Option<K>, lines: u8) {
        let Some(collection) = self.stack.last() else {
            return;
        };
        match previous {
            Some(K::LBracket | K::LBrace) => collection.separator(&mut self.writer, true),
            Some(K::Comment) => self.writer.hard_line(),
            Some(K::Scalar(_) | K::RBracket | K::RBrace) => {
                collection.separator(&mut self.writer, false)
            }
            _ => return,
        }
        if lines > 1 {
            self.writer.hard_line();
        }
    }

    fn close(&mut self, text: &'a str, previous: Option<K>, lines: u8) {
        let collection = self.stack.pop().unwrap();
        let empty = matches!(previous, Some(K::LBracket | K::LBrace));
        let Some((group, indent)) = collection.scopes else {
            if !empty {
                collection.separator(&mut self.writer, true);
            }
            self.writer.text(text);
            return;
        };
        self.writer.end_indent(indent);
        if !empty {
            if lines > 1 {
                self.writer.hard_line();
            }
            if previous == Some(K::Comment) {
                self.writer.hard_line();
            } else if collection.spaced {
                self.writer.line();
            } else {
                self.writer.soft_line();
            }
        }
        self.writer.text(text);
        self.writer.end_group(group);
    }
}

fn comment<'a>(writer: &mut Writer<'a>, text: &'a str, style: CommentStyle) {
    let text = text.trim_end_matches([' ', '\t']);
    if style == CommentStyle::Preserve || text.starts_with("#:") {
        return writer.text(text);
    }
    let body = text
        .strip_prefix("#!")
        .unwrap_or_else(|| text.trim_start_matches('#'));
    writer.text(&text[..text.len() - body.len()]);
    if !body.is_empty() {
        writer.space();
        writer.text(body.strip_prefix([' ', '\t']).unwrap_or(body));
    }
}
