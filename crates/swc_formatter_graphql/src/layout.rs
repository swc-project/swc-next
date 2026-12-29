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
    #[inline]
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
            let gap = self.inner_gap(cursor, item.span.start);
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
        if cursor == end {
            return;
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
        let mut i = 0;
        while i < tokens.len() {
            let t = tokens[i];
            let part = Part::of(t);
            if part == Part::Directive {
                let operation = matches!(
                    tokens[0].kind,
                    K::QueryKw | K::MutationKw | K::SubscriptionKw | K::FragmentKw
                );
                i += self.directives(w, tokens[i - 1], &tokens[i..], operation);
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
            if part == Part::Text {
                i += self.text_run(w, &tokens[i..]);
                continue;
            }
            self.token(w, &tokens[i..], body_start);
            i += t.width();
            if part == Part::Interfaces {
                let start = i;
                while i < tokens.len() && matches!(tokens[i].kind, K::Ampersand | K::Ident) {
                    i += 1;
                }
                w.indent(|w| w.group(false, |w| self.interfaces(w, t, &tokens[start..i])));
            } else if part == Part::Union {
                w.indent(|w| self.union(w, t, &tokens[i..]));
                return;
            } else if part == Part::Locations {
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
            if Part::of(next) != Part::Text {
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
        // An expanded block owns no group, so its opening brace can join
        // the header when the source already has the required space.
        if let Some(&open) = tokens.get(count)
            && expanded_block(open)
            && &self.source.as_bytes()[last.span.end as usize..open.span.start as usize] == b" "
        {
            let header = span_text(self.source, first.span.start..open.span.end);
            self.delimited(w, &tokens[count..], header, open.span.end);
            return count + open.width();
        }
        w.text(span_text(self.source, first.span.start..last.span.end));
        count
    }

    // Consume the run as we print it. An argument list is one indexed step,
    // so only the directive markers, names and argument openers are visible.
    fn directives(
        &self,
        w: &mut Writer<'a>,
        previous: Token,
        tokens: &[Token],
        operation: bool,
    ) -> usize {
        let write = |w: &mut Writer<'a>| {
            let mut i = 0;
            while let Some(&t) = tokens
                .get(i)
                .filter(|t| matches!(t.role, K::Directive | K::Arguments))
            {
                let prev = if i == 0 { previous } else { tokens[i - 1] };
                let space = if i == 0 && !operation {
                    Separator::Soft
                } else if t.kind == K::At {
                    Separator::Line
                } else {
                    Separator::None
                };
                self.separate(w, prev, t, space);
                if t.kind == K::At && t.span.end == tokens[i + 1].span.start {
                    w.text(span_text(self.source, t.span.start..tokens[i + 1].span.end));
                    i += 2;
                    continue;
                }
                self.token(w, &tokens[i..], t.span.end);
                i += t.width();
            }
            i
        };
        if operation {
            w.group(false, write)
        } else {
            w.space();
            w.group(false, |w| w.indent(write))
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

    // Only comments and blank lines affect the layout of interior gaps.
    // A comment before a token needs both '#' and a line ending. A trailing
    // '#' at EOF needs no line ending, so sequence handles its own tail.
    fn inner_gap(&self, start: u32, end: u32) -> &'a str {
        if end - start <= 1 {
            ""
        } else {
            span_text(self.source, start..end)
        }
    }

    fn separate(&self, w: &mut Writer<'a>, prev: Token, next: Token, space: Separator) {
        let gap = self.inner_gap(prev.span.end, next.span.start);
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
        self.delimited(w, tokens, self.text(first), body_start);
    }

    fn delimited(&self, w: &mut Writer<'a>, tokens: &[Token], opening: &'a str, body_start: u32) {
        let first = tokens[0];
        let close = tokens[first.width() - 1];
        let body = &tokens[1..first.width() - 1];
        let role = first.role;
        let expanded = expanded_block(first);
        let empty = body.is_empty()
            && !span_text(self.source, first.span.end..close.span.start).contains('#');
        let print = |w: &mut Writer<'a>| {
            w.text(opening);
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

// Use the same roles to start parts and end text runs. For example, `on`
// introduces a list of locations in a directive but is text in a fragment.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Text,
    Token,
    Directive,
    Interfaces,
    Union,
    Locations,
}

impl Part {
    fn of(t: Token) -> Self {
        if t.width() != 1 {
            return Self::Token;
        }
        match t.kind {
            K::String => Self::Token,
            K::ImplementsKw => Self::Interfaces,
            K::At if t.role == K::Directive => Self::Directive,
            K::Equals if t.role == K::UnionMemberTypes => Self::Union,
            K::OnKw if t.role == K::DirectiveDefinition => Self::Locations,
            _ => Self::Text,
        }
    }
}

fn expanded_block(t: Token) -> bool {
    t.kind == K::LBrace && t.role != K::ObjectValue
}

fn spacing(prev: Token, t: Token) -> Separator {
    match (prev.kind, t.kind) {
        (K::Dollar | K::At | K::LBracket, _)
        | (_, K::Bang | K::Colon | K::RBracket)
        | (K::Spread, K::Ident)
        | (K::Ident, K::LParen) => Separator::None,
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
    // An interior comment needs a line ending, and a blank line needs two.
    // A single byte followed only by indentation cannot contain either.
    if let [_, tail @ ..] = gap.as_bytes()
        && tail.iter().all(|&byte| matches!(byte, b' ' | b'\t'))
    {
        space.write(w);
        return;
    }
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
