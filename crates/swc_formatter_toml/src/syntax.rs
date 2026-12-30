//! Index one top-level entry at a time. A late comment can change the layout
//! of its own collection, but must not introduce breaks in an enclosing table.

use swc_next_formatter_core::GroupRequest;
use swc_next_toml_parser::{
    ErrorKind, Event, EventKind, Sink, Span, SyntaxKind as S, TokenKind as K,
};

use crate::{CollectionLayout, Target, layout::Formatter};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Comma {
    None,
    Always,
    IfBreak,
}

#[derive(Clone, Copy)]
pub(super) struct Token {
    pub kind: K,
    pub span: Span,
    pub lines_before: u8,
    /// Only on collection openers. Fixed inline tables have no group of
    /// their own and must never inherit an enclosing array's trailing comma.
    pub group: Option<GroupRequest>,
    pub comma: Comma,
}

struct Collection {
    opener: usize,
    last_value: Option<usize>,
}

pub(super) struct Index<'a, 'src> {
    formatter: &'a mut Formatter<'src>,
    tokens: Vec<Token>,
    open: Vec<Collection>,
    line_start: u32,
    lines_before: u8,
}

impl<'a, 'src> Index<'a, 'src> {
    pub fn new(formatter: &'a mut Formatter<'src>) -> Self {
        Self {
            formatter,
            tokens: Vec::new(),
            open: Vec::new(),
            line_start: 0,
            lines_before: 0,
        }
    }

    fn value(&mut self) {
        if let Some(collection) = self.open.last_mut() {
            collection.last_value = Some(self.tokens.len() - 1);
        }
    }

    fn close(&mut self) {
        let collection = self.open.pop().unwrap();
        let Some(last) = collection.last_value else {
            return;
        };
        if self.tokens[collection.opener].group.is_none() {
            self.tokens[last].comma = Comma::None;
        } else if self.formatter.options.collection_layout == CollectionLayout::Preserve {
            self.tokens[last].comma = Comma::IfBreak;
        } else if self.tokens[last].comma == Comma::Always {
            self.tokens[collection.opener].group = Some(GroupRequest::Expanded);
        }
    }

    fn newline(&mut self, span: Span) {
        let Some(collection) = self.open.last() else {
            self.flush(span.start);
            self.line_start = span.end;
            return;
        };
        if self.formatter.options.collection_layout == CollectionLayout::Preserve {
            self.tokens[collection.opener].group = Some(GroupRequest::Expanded);
            self.lines_before = (self.lines_before + 1).min(2);
        } else {
            self.lines_before = 1;
        }
    }

    fn flush(&mut self, end: u32) {
        self.formatter
            .entry(&self.tokens, (self.line_start..end).into());
        self.tokens.clear();
        self.lines_before = 0;
    }
}

impl Sink<Result<(), (ErrorKind, Span)>> for Index<'_, '_> {
    // Most parser call sites know the event kind. Inlining lets the compiler
    // fold this match and eliminate calls for whitespace and ignored boundaries.
    #[inline(always)]
    fn event(&mut self, event: Event) -> Result<(), (ErrorKind, Span)> {
        let span = event.span;
        match event.kind {
            EventKind::Error(kind) => return Err((kind, span)),
            EventKind::Start(S::Array | S::InlineTable) => {
                self.open.push(Collection {
                    opener: self.tokens.len(),
                    last_value: None,
                });
            }
            EventKind::End(S::Array | S::InlineTable) => {
                self.close();
                self.value();
            }
            EventKind::End(S::Document) => self.flush(span.end),
            EventKind::Start(_) | EventKind::End(_) => {}
            EventKind::Token(K::Bom) => self.line_start = span.end,
            // The formatter reconstructs key separators from the next token.
            EventKind::Token(K::Whitespace | K::Dot | K::Equals) => {}
            EventKind::Token(K::Comma) => {
                // A comment may occur between the value and its comma.
                let value = self.open.last().unwrap().last_value.unwrap();
                self.tokens[value].comma = Comma::Always;
            }
            EventKind::Token(K::Newline) => self.newline(span),
            EventKind::Token(kind) => {
                let group = match kind {
                    K::LBracket => Some(GroupRequest::Auto),
                    K::LBrace if self.formatter.options.target == Target::V1_1 => {
                        Some(GroupRequest::Auto)
                    }
                    K::Comment => {
                        if let Some(collection) = self.open.last() {
                            self.tokens[collection.opener].group = Some(GroupRequest::Expanded);
                        }
                        None
                    }
                    _ => None,
                };
                self.tokens.push(Token {
                    kind,
                    span,
                    lines_before: std::mem::take(&mut self.lines_before),
                    group,
                    comma: Comma::None,
                });
                if matches!(kind, K::Scalar(_)) {
                    self.value();
                }
            }
        }
        Ok(())
    }
}
