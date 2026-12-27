//! Index one top-level item at a time. Each region records the distance
//! to its next sibling. Whitespace stays in source gaps, comments are leaves.

use swc_next_css_parser::{
    ErrorKind, Event, EventKind, ParseOptions, Sink, Span, SyntaxKind as S, TokenKind as K,
    parse_style_block_with, parse_with,
};

use crate::{Dialect, Error};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Region(S),
    Token(K),
}

pub(super) struct Entry {
    pub kind: Kind,
    pub span: Span,
    width: usize,
}

#[derive(Clone, Copy)]
pub(super) struct Node<'t> {
    pub kind: Kind,
    pub span: Span,
    pub children: &'t [Entry],
}

/// Return a complete component without walking its descendants.
pub(super) fn single(nodes: &[Entry]) -> Option<Node<'_>> {
    let (entry, children) = nodes.split_first()?;
    (entry.width == nodes.len()).then_some(Node {
        kind: entry.kind,
        span: entry.span,
        children,
    })
}

pub(super) fn has_multiple(nodes: &[Entry]) -> bool {
    nodes.first().is_some_and(|first| first.width < nodes.len())
}

/// Return the entry offset of a token at this level, skipping whole regions.
pub(super) fn find_token(nodes: &[Entry], token: K) -> Option<usize> {
    let mut offset = 0;
    while let Some(node) = nodes.get(offset) {
        if node.kind == Kind::Token(token) {
            return Some(offset);
        }
        offset += node.width;
    }
    None
}

pub(super) fn siblings(mut nodes: &[Entry]) -> impl Iterator<Item = Node<'_>> + Clone {
    std::iter::from_fn(move || {
        let first = nodes.first()?;
        let (node, rest) = nodes.split_at(first.width);
        nodes = rest;
        Some(Node {
            kind: first.kind,
            span: first.span,
            children: &node[1..],
        })
    })
}

#[derive(Clone, Copy)]
pub(super) enum Root {
    Stylesheet,
    StyleBlock,
}

pub(super) fn parse(
    source: &str,
    dialect: Dialect,
    root: Root,
    mut emit: impl FnMut(Node<'_>),
) -> Result<(), Error> {
    if source.len() > u32::MAX as usize {
        return Err(Error {
            span: (0..0).into(),
            message: "CSS source exceeds u32::MAX bytes",
        });
    }
    // Index a single rule, then reuse its storage for the next one.
    // The formatter accepts PostCSS extensions in .css files too.
    let (options, estimate) = match dialect {
        Dialect::Css | Dialect::PostCss => (ParseOptions::POSTCSS, (source.len() / 8).max(4)),
        Dialect::Scss | Dialect::Less => (ParseOptions { dialect }, (source.len() / 5).max(8)),
    };
    let mut index = Index {
        nodes: Vec::with_capacity(estimate.min(128).next_power_of_two()),
        open: 0,
        emit: &mut emit,
        error: None,
    };
    match root {
        Root::Stylesheet => parse_with(source, options, &mut index),
        Root::StyleBlock => parse_style_block_with(source, options, &mut index),
    }
    if let Some(error) = index.error {
        return Err(error);
    }
    debug_assert_eq!(index.open, 0);
    Ok(())
}

// Erase only the per-item callback so file, range and attribute formatting
// share the same parser. Individual events still use a concrete sink.
struct Index<'a> {
    emit: &'a mut dyn FnMut(Node<'_>),
    nodes: Vec<Entry>,
    // One-based index of the innermost open region, or zero at the root.
    open: usize,
    error: Option<Error>,
}

impl Sink for Index<'_> {
    // The parser knows the event variant at each call site. Keep the hot
    // operations here and the complete rule callback out of the token loop.
    #[inline(always)]
    fn event(&mut self, event: Event) {
        let span = event.span;
        if let Some(error) = &mut self.error {
            // Highlight the offending token, leaving missing tokens at EOF empty.
            if matches!(event.kind, EventKind::Token(_)) && span.start == error.span.start {
                error.span = span;
            }
            return;
        }
        match event.kind {
            EventKind::Error(kind) => {
                self.error = Some(Error {
                    span,
                    message: message(kind),
                });
            }
            EventKind::Start(S::Stylesheet) | EventKind::End(S::Stylesheet) => {}
            EventKind::Start(kind) => {
                // A region has no width until it closes. Use the slot to
                // link to its parent instead of maintaining a second stack.
                self.nodes.push(Entry {
                    kind: Kind::Region(kind),
                    span,
                    width: self.open,
                });
                self.open = self.nodes.len();
            }
            EventKind::End(_) => {
                let start = self.open - 1;
                let width = self.nodes.len() - start;
                let node = &mut self.nodes[start];
                self.open = node.width;
                node.span.end = span.end;
                node.width = width;
                if self.open == 0 {
                    self.flush();
                }
            }
            EventKind::Token(K::Whitespace | K::Bom) => {}
            EventKind::Token(kind) => {
                self.nodes.push(Entry {
                    kind: Kind::Token(kind),
                    span,
                    width: 1,
                });
                if self.open == 0 {
                    self.flush();
                }
            }
        }
    }
}

impl Index<'_> {
    fn flush(&mut self) {
        let (first, children) = self.nodes.split_first().unwrap();
        (self.emit)(Node {
            kind: first.kind,
            span: first.span,
            children,
        });
        self.nodes.clear();
    }
}

#[cold]
fn message(kind: ErrorKind) -> &'static str {
    match kind {
        ErrorKind::Expected(K::RParen) => "Unclosed CSS parenthesis",
        ErrorKind::Expected(K::RBracket) => "Unclosed CSS bracket",
        ErrorKind::Expected(K::RBrace) => "Unclosed CSS block",
        ErrorKind::Expected(K::LBrace) => "Expected CSS rule block",
        ErrorKind::Expected(K::Semicolon) => "Unterminated CSS at-rule",
        ErrorKind::Expected(_) => "Missing CSS delimiter",
        ErrorKind::Unexpected => "Unexpected CSS token",
        ErrorKind::ExpectedValue => "Missing CSS value",
        ErrorKind::ExpectedSelector => "Missing CSS selector",
        ErrorKind::InvalidString => "Invalid CSS string",
        ErrorKind::InvalidUrl => "Invalid CSS URL",
        ErrorKind::InvalidEscape => "Invalid CSS escape",
        ErrorKind::UnterminatedComment => "Unterminated CSS comment",
        ErrorKind::NestingLimit => "CSS nesting limit exceeded",
    }
}
