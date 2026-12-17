//! Index the parser's classified tokens. A parent can visit its immediate
//! children without scanning the contents of their delimited groups.

use swc_next_graphql_parser::{ErrorKind, EventKind, Span, SyntaxKind as K, span_text};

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

    pub fn directive(self) -> bool {
        self.kind == K::At && self.role == K::Directive
    }
}

pub(super) fn parse(source: &str) -> Result<(Vec<Token>, IgnoreMarkers), Error> {
    if source.len() > u32::MAX as usize {
        return Err(Error {
            span: (0..0).into(),
            message: "GraphQL source exceeds u32::MAX bytes",
        });
    }
    let mut tokens: Vec<Token> = Vec::new();
    let mut ignore_markers = IgnoreMarkers::default();
    if source
        .trim_start_matches([' ', '\n', '\r', '\t', '\u{feff}'])
        .is_empty()
    {
        return Ok((tokens, ignore_markers));
    }
    let mut opens = Vec::new();
    let mut error: Option<Error> = None;
    swc_next_graphql_parser::parse(source, |event| {
        if let Some(error) = &mut error {
            // Parser diagnostics are zero-width. Highlight the offending token
            // when one follows at that offset, keeping missing tokens at EOF empty.
            if let EventKind::Token { .. } = event.kind
                && event.span.start == error.span.start
            {
                error.span = event.span;
            }
            return;
        }
        let span = event.span;
        match event.kind {
            EventKind::Error(kind) => {
                error = Some(Error {
                    span,
                    message: match kind {
                        ErrorKind::Unexpected => "Unexpected GraphQL token",
                        ErrorKind::Expected(_) => "Missing GraphQL token",
                        ErrorKind::InvalidNumber => "Invalid GraphQL number",
                        ErrorKind::InvalidString => "Invalid GraphQL string",
                        ErrorKind::NestingLimit => "GraphQL nesting limit exceeded",
                    },
                });
            }
            EventKind::Token { kind, owner } => {
                match kind {
                    // Comments and optional commas live in the gaps between tokens.
                    K::Comment => {
                        ignore_markers.record(source, span);
                        return;
                    }
                    K::Comma => return,
                    K::LBracket | K::LBrace | K::LParen => opens.push(tokens.len()),
                    K::RBracket | K::RBrace | K::RParen => {
                        let open = opens.pop().expect("balanced parser events");
                        tokens[open].width = (tokens.len() + 1 - open) as u32;
                    }
                    _ => {}
                }
                let role = match owner.kind {
                    K::Name | K::StringValue => owner.parent.unwrap_or(owner.kind),
                    _ => owner.kind,
                };
                tokens.push(Token {
                    kind,
                    role,
                    span,
                    width: 1,
                });
            }
            EventKind::Start(_) | EventKind::End(_) => {}
        }
    });
    if let Some(error) = error {
        return Err(error);
    }
    debug_assert!(opens.is_empty());
    Ok((tokens, ignore_markers))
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
        let head = if first.description() {
            tokens[1]
        } else {
            first
        };
        let mut end = first.width();
        while let Some(&token) = tokens.get(end) {
            if starts_item(parent, head, tokens[end - 1], token) {
                break;
            }
            end += token.width();
        }
        let (item, rest) = tokens.split_at(end);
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

fn starts_item(parent: K, head: Token, previous: Token, token: Token) -> bool {
    if previous.description() {
        return false;
    }
    if token.description() {
        return true;
    }
    match parent {
        K::Document => match token.kind {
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
        },
        K::SelectionSet => {
            token.kind == K::Spread
                || (token.kind == K::Ident
                    && matches!(token.role, K::Alias | K::Field)
                    && previous.kind != K::Colon)
        }
        K::VariableDefinitions => token.kind == K::Dollar,
        K::ListValue => previous.kind != K::Dollar,
        K::SchemaDefinition | K::SchemaExtension => token.role == K::OperationType,
        K::EnumValuesDefinition => token.role == K::EnumValue,
        _ => {
            token.kind == K::Ident
                && matches!(
                    token.role,
                    K::FieldDefinition | K::InputValueDefinition | K::Argument | K::ObjectField
                )
        }
    }
}
