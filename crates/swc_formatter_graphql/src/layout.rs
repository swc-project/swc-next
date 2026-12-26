//! Layout of GraphQL productions. Each list owns its delimiters, separators
//! and intervening comments. Nested groups choose their own flat layout.

use memchr::memchr2;
use swc_next_formatter_core::Writer;
use swc_next_graphql_parser::{SyntaxKind as K, span_text};

use crate::{
    SyntaxOptions, string,
    syntax::{IgnoreMarkers, Token, items},
};

pub(super) struct Formatter<'a> {
    pub source: &'a str,
    pub options: SyntaxOptions,
    pub ignore_markers: IgnoreMarkers,
}

#[derive(Clone, Copy, PartialEq)]
enum Separator {
    None,
    Space,
    Line,
    Hard,
    Soft,
    Comma,
}

impl Separator {
    fn write(self, w: &mut Writer<'_>) {
        match self {
            Self::None => {}
            Self::Space => w.space(),
            Self::Line => w.line(),
            Self::Soft => w.soft_line(),
            Self::Hard => w.hard_line(),
            Self::Comma => {
                w.if_flat(", ");
                w.soft_line();
            }
        }
    }
}

impl<'a> Formatter<'a> {
    pub fn definitions(&self, w: &mut Writer<'a>, tokens: &[Token], start: u32, end: u32) {
        self.sequence(w, tokens, K::Document, start, end, Separator::None);
    }

    fn sequence(
        &self,
        w: &mut Writer<'a>,
        tokens: &[Token],
        parent: K,
        start: u32,
        end: u32,
        opening: Separator,
    ) {
        let separator = match parent {
            K::Arguments
            | K::ArgumentsDefinition
            | K::VariableDefinitions
            | K::ListValue
            | K::ObjectValue => Separator::Comma,
            _ => Separator::Hard,
        };
        let preserve_blank = !matches!(
            parent,
            K::VariableDefinitions | K::ObjectValue | K::ListValue
        );
        let mut cursor = start;
        for item in items(
            self.source,
            tokens,
            parent,
            (start..end).into(),
            &self.ignore_markers,
        ) {
            let gap = span_text(self.source, cursor..item.span.start);
            let first_item = cursor == start;
            let before = if first_item { opening } else { separator };
            before_item(w, gap, before, first_item, preserve_blank);
            cursor = item.span.end;
            if item.ignored {
                w.literal_text(span_text(self.source, item.span));
            } else {
                self.item(w, item.tokens, parent);
            }
        }
        let trailing = span_text(self.source, cursor..end);
        if trailing.contains('#') {
            if tokens.is_empty() {
                w.hard_line();
            }
            comments(w, trailing, tokens.is_empty(), false);
            w.break_parent();
        }
    }

    fn item(&self, w: &mut Writer<'a>, mut item: &[Token], parent: K) {
        if let [token] = item {
            self.leaf(w, *token);
            return;
        }
        if item[0].description() {
            let raw = self.text(item[0]);
            string::write(w, raw);
            let space = if parent == K::ArgumentsDefinition && !raw.starts_with("\"\"\"") {
                Separator::Line
            } else {
                Separator::Hard
            };
            self.separate(w, item[0], item[1], space);
            item = &item[1..];
        }
        if item[0].kind == K::UnionKw || (item[0].kind == K::ExtendKw && item[1].kind == K::UnionKw)
        {
            w.group(false, |w| self.parts(w, item));
        } else {
            self.parts(w, item);
        }
    }

    fn parts(&self, w: &mut Writer<'a>, tokens: &[Token]) {
        let operation = matches!(
            tokens[0].kind,
            K::QueryKw | K::MutationKw | K::SubscriptionKw | K::FragmentKw
        );
        let mut i = 0;
        while i < tokens.len() {
            let t = tokens[i];
            if t.directive() {
                let start = i;
                while i < tokens.len() && tokens[i].directive() {
                    i += 2; // @ and the directive name
                    if let Some(args) = tokens.get(i).filter(|t| t.kind == K::LParen) {
                        i += args.width();
                    }
                }
                self.directives(w, tokens[start - 1], &tokens[start..i], operation);
                continue;
            }
            // Field blocks have no separate AST node in GraphQL. Comments
            // before their opening brace belong to the first field.
            let mut body_start = t.span.end;
            if i > 0 {
                let prev = tokens[i - 1];
                if t.kind == K::LBrace
                    && matches!(
                        t.role,
                        K::FieldsDefinition
                            | K::InputFieldsDefinition
                            | K::EnumValuesDefinition
                            | K::SchemaDefinition
                            | K::SchemaExtension
                    )
                {
                    body_start = prev.span.end;
                    w.space();
                } else {
                    self.separate(w, prev, t, spacing(prev, t));
                }
            }
            if plain_text(t) {
                i += self.text_run(w, &tokens[i..]);
                continue;
            }
            self.token(w, &tokens[i..], body_start);
            i += t.width();
            if t.kind == K::ImplementsKw {
                let start = i;
                while i < tokens.len() && matches!(tokens[i].kind, K::Ampersand | K::Ident) {
                    i += 1;
                }
                w.indent(|w| w.group(false, |w| self.interfaces(w, t, &tokens[start..i])));
            } else if t.role == K::UnionMemberTypes && t.kind == K::Equals {
                w.indent(|w| self.union(w, t, &tokens[i..]));
                return;
            } else if t.kind == K::OnKw && t.role == K::DirectiveDefinition {
                self.locations(w, t, &tokens[i..]);
                return;
            }
        }
    }

    // Borrow a single source slice for adjacent leaves whose gaps already
    // match the output. Comments and noncanonical spacing end the run.
    fn text_run(&self, w: &mut Writer<'a>, tokens: &[Token]) -> usize {
        let first = tokens[0];
        let mut last = first;
        let mut count = 1;
        for &next in &tokens[1..] {
            if !plain_text(next) {
                break;
            }
            let gap = &self.source.as_bytes()[last.span.end as usize..next.span.start as usize];
            if !matches!(
                (spacing(last, next), gap),
                (Separator::None, b"") | (Separator::Space, b" ")
            ) {
                break;
            }
            last = next;
            count += 1;
        }
        w.text(span_text(self.source, first.span.start..last.span.end));
        count
    }

    fn directives(&self, w: &mut Writer<'a>, previous: Token, tokens: &[Token], operation: bool) {
        let write = |w: &mut Writer<'a>| {
            let mut i = 0;
            while i < tokens.len() {
                let t = tokens[i];
                let prev = if i == 0 { previous } else { tokens[i - 1] };
                let space = if i == 0 && !operation {
                    Separator::Soft
                } else if t.kind == K::At {
                    Separator::Line
                } else {
                    Separator::None
                };
                self.separate(w, prev, t, space);
                self.token(w, &tokens[i..], t.span.end);
                i += t.width();
            }
        };
        if operation {
            w.group(false, write);
        } else {
            w.space();
            w.group(false, |w| w.indent(write));
        }
    }

    // The punctuation belongs to the list. Associate intervening comments
    // with the next name even when they precede the input separator.
    fn interfaces(&self, w: &mut Writer<'a>, mut prev: Token, tokens: &[Token]) {
        for &name in tokens.iter().filter(|t| t.kind == K::Ident) {
            let space = if prev.kind == K::ImplementsKw {
                Separator::Space
            } else {
                w.text(" &");
                Separator::Line
            };
            self.separate(w, prev, name, space);
            w.text(self.text(name));
            prev = name;
        }
    }

    fn union(&self, w: &mut Writer<'a>, mut prev: Token, tokens: &[Token]) {
        for &name in tokens.iter().filter(|t| t.kind == K::Ident) {
            self.separate(w, prev, name, Separator::Line);
            if prev.kind == K::Equals {
                w.if_break("| ");
            } else {
                w.text("| ");
            }
            w.text(self.text(name));
            prev = name;
        }
    }

    fn locations(&self, w: &mut Writer<'a>, mut prev: Token, tokens: &[Token]) {
        for &name in tokens.iter().filter(|t| t.kind == K::Location) {
            if prev.kind != K::OnKw {
                w.text(" |");
            }
            self.separate(w, prev, name, Separator::Space);
            w.text(self.text(name));
            prev = name;
        }
    }

    fn separate(&self, w: &mut Writer<'a>, prev: Token, next: Token, space: Separator) {
        let gap = span_text(self.source, prev.span.end..next.span.start);
        if gap.contains('#') {
            comments(w, gap, false, true);
        } else {
            space.write(w);
        }
    }

    fn text(&self, t: Token) -> &'a str {
        span_text(self.source, t.span)
    }

    fn leaf(&self, w: &mut Writer<'a>, token: Token) {
        if token.kind == K::String {
            string::write(w, self.text(token));
        } else {
            w.text(self.text(token));
        }
    }

    fn token(&self, w: &mut Writer<'a>, tokens: &[Token], body_start: u32) {
        let first = tokens[0];
        if first.width() == 1 {
            self.leaf(w, first);
            return;
        }
        let close = tokens[first.width() - 1];
        let body = &tokens[1..first.width() - 1];
        let role = first.role;
        if role == K::ListType {
            w.text("[");
            self.separate(w, first, body[0], Separator::None);
            self.parts(w, body);
            self.separate(w, *body.last().unwrap(), close, Separator::None);
            w.text("]");
            return;
        }
        let expanded = first.kind == K::LBrace && role != K::ObjectValue;
        let empty = body.is_empty()
            && !span_text(self.source, first.span.end..close.span.start).contains('#');
        let print = |w: &mut Writer<'a>| {
            w.text(self.text(first));
            if !empty {
                let edge = if expanded {
                    Separator::Hard
                } else if role == K::ObjectValue && self.options.bracket_spacing {
                    Separator::Line
                } else {
                    Separator::Soft
                };
                w.indent(|w| self.sequence(w, body, role, body_start, close.span.start, edge));
                edge.write(w);
            }
            w.text(self.text(close));
        };
        if expanded {
            print(w);
        } else {
            w.group(false, print);
        }
    }
}

// Leave strings, delimited groups and introducers of special layouts to their printers.
fn plain_text(t: Token) -> bool {
    t.width() == 1
        && !matches!(
            t.kind,
            K::String | K::At | K::ImplementsKw | K::OnKw | K::Equals
        )
}

fn spacing(prev: Token, t: Token) -> Separator {
    match (prev.kind, t.kind) {
        (K::Dollar | K::At, _) | (_, K::Bang | K::Colon) | (K::Spread, K::Ident) => Separator::None,
        (K::Ident, K::LParen) => Separator::None,
        _ => Separator::Space,
    }
}

fn blank_line(gap: &str) -> bool {
    let mut bytes = gap.as_bytes().iter();
    let Some(&first) = bytes.find(|&&byte| matches!(byte, b'\r' | b'\n')) else {
        return false;
    };
    if first == b'\r' && bytes.as_slice().first() == Some(&b'\n') {
        bytes.next();
    }
    matches!(
        bytes.find(|&&byte| !matches!(byte, b' ' | b'\t')),
        Some(b'\r' | b'\n')
    )
}

fn before_item<'a>(
    w: &mut Writer<'a>,
    gap: &'a str,
    space: Separator,
    first: bool,
    preserve_blank: bool,
) {
    if gap.contains('#') {
        if first && space != Separator::None {
            w.hard_line();
        }
        comments(w, gap, first, true);
        return;
    }
    space.write(w);
    if !first && preserve_blank && blank_line(gap) {
        w.hard_line();
    }
}

// The owning sequence supplies the newline after its final comment.
fn comments<'a>(w: &mut Writer<'a>, mut gap: &'a str, mut first: bool, following: bool) {
    while let Some(start) = gap.find('#') {
        let (prefix, rest) = gap.split_at(start);
        let end = memchr2(b'\r', b'\n', rest.as_bytes()).unwrap_or(rest.len());
        let (comment, suffix) = rest.split_at(end);
        let own_line = first || prefix.contains(['\r', '\n']);
        if !first {
            if own_line {
                w.hard_line();
                if blank_line(prefix) {
                    w.hard_line();
                }
            } else {
                w.space();
            }
        }
        w.text(comment.trim_end());
        first = false;
        gap = suffix;
    }
    if following {
        w.hard_line();
        if blank_line(gap) {
            w.hard_line();
        }
    }
}
