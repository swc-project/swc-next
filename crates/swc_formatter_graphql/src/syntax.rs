//! Index the parser's classified tokens. A parent can visit its immediate
//! children without scanning the contents of their delimited groups.

use swc_next_graphql_parser::{
    ErrorKind, Event, EventKind, Sink, Span, SyntaxKind as K, parse_with, span_text,
};

use crate::Error;

#[derive(Clone, Copy)]
pub(super) struct Token {
    pub kind: K,
    pub role: K,
    pub span: Span,
    // Number of tokens through the matching closer, or one for a leaf.
    width: u32,
}

impl Token {
    pub fn width(self) -> usize {
        self.width as usize
    }

    pub fn description(self) -> bool {
        self.role == K::Description
    }
}

#[derive(Default)]
pub(super) struct Parsed {
    pub tokens: Vec<Token>,
    pub ignore_markers: IgnoreMarkers,
    pub comments_and_descriptions: usize,
}

pub(super) fn parse(source: &str) -> Result<Parsed, Error> {
    if source.len() > u32::MAX as usize {
        return Err(Error {
            span: (0..0).into(),
            message: "GraphQL source exceeds u32::MAX bytes",
        });
    }
    if source
        .trim_start_matches([' ', '\n', '\r', '\t', '\u{feff}'])
        .is_empty()
    {
        return Ok(Parsed::default());
    }
    // Budget roughly one token per eight source bytes. A long comment or
    // description may dominate the input, so cap the initial allocation.
    let capacity = (source.len() / 8).clamp(4, 128);
    let mut index = Index {
        source,
        parsed: Parsed {
            tokens: Vec::with_capacity(capacity.next_power_of_two()),
            ..Parsed::default()
        },
        open: 0,
        error: None,
    };
    parse_with(source, &mut index);
    if let Some(error) = index.error {
        return Err(error);
    }
    debug_assert_eq!(index.open, 0);
    Ok(index.parsed)
}

struct Index<'a> {
    source: &'a str,
    parsed: Parsed,
    // Until a group closes, its opener's width links to the enclosing opener.
    // The index is one-based, with zero at the root.
    open: u32,
    error: Option<Error>,
}

impl Sink for Index<'_> {
    // The parser knows each event variant at the call site. Discard region
    // boundaries there and pass only the classified token to the index.
    #[inline(always)]
    fn event(&mut self, event: Event) {
        let span = event.span;
        match event.kind {
            EventKind::Start(_) | EventKind::End(_) => {}
            EventKind::Error(kind) => {
                if self.error.is_none() {
                    self.error = Some(Error {
                        span,
                        message: message(kind),
                    });
                }
            }
            EventKind::Token { kind, owner } => {
                if let Some(error) = &mut self.error {
                    // Highlight an offending token at the diagnostic offset, leaving
                    // missing tokens at EOF empty.
                    if span.start == error.span.start {
                        error.span = span;
                    }
                    return;
                }
                let role = match owner.kind {
                    K::Name | K::StringValue => owner.parent.unwrap_or(owner.kind),
                    _ => owner.kind,
                };
                self.push_token(kind, role, span);
            }
        }
    }
}

impl Index<'_> {
    #[inline]
    fn push_token(&mut self, kind: K, role: K, span: Span) {
        let parsed = &mut self.parsed;
        let width = match kind {
            // Comments and optional commas live in the gaps between tokens.
            K::Comment => {
                parsed.comments_and_descriptions += 1;
                parsed.ignore_markers.record(self.source, span);
                return;
            }
            K::Comma => return,
            K::String if role == K::Description => {
                parsed.comments_and_descriptions += 1;
                1
            }
            // List types have no layout choices of their own. Keep their
            // brackets in the surrounding text run, even for nested types.
            K::LBracket | K::RBracket if role == K::ListType => 1,
            K::LBracket | K::LBrace | K::LParen => {
                std::mem::replace(&mut self.open, parsed.tokens.len() as u32 + 1)
            }
            K::RBracket | K::RBrace | K::RParen => {
                let start = self.open as usize - 1;
                let width = (parsed.tokens.len() + 1 - start) as u32;
                self.open = std::mem::replace(&mut parsed.tokens[start].width, width);
                1
            }
            _ => 1,
        };
        parsed.tokens.push(Token {
            kind,
            role,
            span,
            width,
        });
    }
}

#[cold]
fn message(kind: ErrorKind) -> &'static str {
    match kind {
        ErrorKind::Unexpected => "Unexpected GraphQL token",
        ErrorKind::Expected(_) => "Missing GraphQL token",
        ErrorKind::InvalidNumber => "Invalid GraphQL number",
        ErrorKind::InvalidString => "Invalid GraphQL string",
        ErrorKind::NestingLimit => "GraphQL nesting limit exceeded",
    }
}

pub(super) struct Item<'t> {
    pub tokens: &'t [Token],
    pub span: Span,
    pub ignored: bool,
}

// Gaps between siblings always contain complete comments, so only the
// starting offsets of ignore comments are needed, in source order.
#[derive(Default)]
pub(super) struct IgnoreMarkers {
    starts: Vec<u32>,
}

impl IgnoreMarkers {
    const MARKER: &str = "prettier-ignore";

    fn record(&mut self, source: &str, span: Span) {
        let text = span_text(source, span.start + 1..span.end);
        if text.len() >= Self::MARKER.len() && text.trim() == Self::MARKER {
            self.starts.push(span.start);
        }
    }

    // Return the trailing and leading markers for the siblings around a gap.
    fn in_gap(&self, source: &str, start: u32, end: u32, first: bool) -> (bool, bool) {
        // Even the shortest marker needs a leading '#'.
        if end - start <= Self::MARKER.len() as u32 {
            return (false, false);
        }
        let index = self.starts.partition_point(|&pos| pos < start);
        let Some(&pos) = self.starts.get(index).filter(|&&pos| pos < end) else {
            return (false, false);
        };
        if first || span_text(source, start..pos).contains(['\r', '\n']) {
            return (false, true);
        }
        // Only the first marker can share a line with the preceding sibling.
        let leading = self.starts.get(index + 1).is_some_and(|&pos| pos < end);
        (true, leading)
    }
}

/// Siblings in a definition list, selection set, argument list or value.
/// The parser resolves contextual names, including aliases and keywords used
/// as identifiers. No source spelling or source line break decides a boundary.
pub(super) fn items<'t>(
    source: &str,
    mut tokens: &'t [Token],
    parent: K,
    bounds: Span,
    ignore_markers: &IgnoreMarkers,
) -> impl Iterator<Item = Item<'t>> {
    let has_ignore = !ignore_markers.starts.is_empty();
    let mut leading_ignore = has_ignore
        && tokens.first().is_some_and(|first| {
            ignore_markers
                .in_gap(source, bounds.start, first.span.start, true)
                .1
        });
    std::iter::from_fn(move || {
        let first = *tokens.first()?;
        let (item, rest) = tokens.split_at(item_width(parent, tokens));
        let end = item.last().unwrap().span.end;
        let (trailing_ignore, next_ignore) = if has_ignore {
            let next = rest.first().map_or(bounds.end, |token| token.span.start);
            ignore_markers.in_gap(source, end, next, false)
        } else {
            (false, false)
        };
        let ignored = leading_ignore || trailing_ignore;
        leading_ignore = next_ignore;
        tokens = rest;
        Some(Item {
            tokens: item,
            span: (first.span.start..end).into(),
            ignored,
        })
    })
}

// The index contains only valid productions. For a value, a scalar or
// delimited group occupies one indexed step, and a variable is '$' and a name.
fn value_width(first: Token) -> usize {
    first.width() + usize::from(first.kind == K::Dollar)
}

fn item_width(parent: K, tokens: &[Token]) -> usize {
    let first = tokens[0];
    match parent {
        // Both forms begin with a name and a colon.
        K::Arguments | K::ObjectValue => return 2 + value_width(tokens[2]),
        K::ListValue => return value_width(first),
        // Each root operation is an operation type, a colon and a named type.
        K::SchemaDefinition | K::SchemaExtension => return 3,
        K::SelectionSet => {
            return scan_item(tokens, 1, |previous, token| {
                token.kind == K::Spread
                    || (token.kind == K::Ident
                        && matches!(token.role, K::Alias | K::Field)
                        && previous.kind != K::Colon)
            });
        }
        _ => {}
    }

    // Start after the head so a leading description stays with its definition.
    let offset = usize::from(first.description());
    let head = tokens[offset];
    let end = offset + head.width();
    match parent {
        K::Document => scan_item(tokens, end, |previous, token| {
            token.description() || starts_definition(head, previous, token)
        }),
        K::VariableDefinitions => scan_item(tokens, end, |_, token| {
            token.description() || token.kind == K::Dollar
        }),
        K::EnumValuesDefinition => scan_item(tokens, end, |_, token| {
            token.description() || token.role == K::EnumValue
        }),
        _ => scan_item(tokens, end, |_, token| {
            token.description()
                || (token.kind == K::Ident
                    && matches!(token.role, K::FieldDefinition | K::InputValueDefinition))
        }),
    }
}

fn scan_item(
    tokens: &[Token],
    mut end: usize,
    starts_next: impl Fn(Token, Token) -> bool,
) -> usize {
    while let Some(&token) = tokens.get(end) {
        if starts_next(tokens[end - 1], token) {
            break;
        }
        end += token.width();
    }
    end
}

fn starts_definition(head: Token, previous: Token, token: Token) -> bool {
    match token.kind {
        K::LBrace if token.role == K::SelectionSet => {
            previous.kind == K::RBrace
                || !matches!(
                    head.kind,
                    K::QueryKw | K::MutationKw | K::SubscriptionKw | K::FragmentKw
                )
        }
        K::QueryKw
        | K::MutationKw
        | K::SubscriptionKw
        | K::FragmentKw
        | K::ExtendKw
        | K::SchemaKw
        | K::ScalarKw
        | K::TypeKw
        | K::InterfaceKw
        | K::UnionKw
        | K::EnumKw
        | K::InputKw
        | K::DirectiveKw => previous.kind != K::ExtendKw,
        _ => false,
    }
}
