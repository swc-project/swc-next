use std::cell::OnceCell;

use crate::document::{BlockKind, Document, parse_document_with_options};
use swc_next_markdown_parser::{
    Inline, InlineKind, ParseOptions, Span, delimiter_flanking, emphasis_runs_match, span_text,
};

mod literals;

use literals::LiteralRuns;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Neighbor {
    Boundary,
    Word,
    Symbol,
}

fn neighbor(ch: char) -> Neighbor {
    use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory};

    if ch.is_whitespace() || ch.is_ascii_punctuation() {
        return Neighbor::Boundary;
    }
    match ch.general_category_group() {
        GeneralCategoryGroup::Punctuation => Neighbor::Boundary,
        GeneralCategoryGroup::Symbol => Neighbor::Symbol,
        _ => Neighbor::Word,
    }
}

#[derive(Clone, Copy)]
enum Spelling {
    Check,
    Preferred,
    Source,
}

#[derive(Clone, Copy)]
pub(super) struct Emphasis<'a> {
    scope: &'a EmphasisScope<'a>,
    italic: bool,
    strong_adjoins_word: bool,
    spelling: Spelling,
}

impl<'a> Emphasis<'a> {
    pub(super) fn inside_inline(self) -> Self {
        Self {
            strong_adjoins_word: false,
            ..self
        }
    }

    pub(super) fn inside_resolved_link(self, scope: &'a EmphasisScope<'a>) -> Self {
        // Delimiters in a resolved link label are paired in their own scope.
        Emphasis {
            scope,
            italic: self.italic,
            strong_adjoins_word: false,
            spelling: Spelling::Check,
        }
    }

    pub(super) fn inside_unresolved_reference(self) -> Self {
        // The enclosing pair was checked against the label's source markers.
        let spelling = match self.spelling {
            Spelling::Check => Spelling::Check,
            Spelling::Preferred | Spelling::Source => Spelling::Source,
        };
        Self {
            spelling,
            ..self.inside_inline()
        }
    }

    pub(super) fn pair(
        self,
        nodes: &[Inline],
        index: usize,
        children: &[Inline],
    ) -> (&'a str, Self) {
        let pair = self.scope.preferred(nodes, index, children, self);
        let spelling = match self.spelling {
            Spelling::Check if self.scope.can_normalize(nodes, index, children, &pair) => {
                Spelling::Preferred
            }
            Spelling::Check => Spelling::Source,
            decided => decided,
        };
        let marker = if matches!(spelling, Spelling::Source) {
            pair.original
        } else {
            pair.preferred
        };
        (
            marker,
            Self {
                spelling,
                ..pair.context
            },
        )
    }
}

pub(super) struct EmphasisScope<'a> {
    document: &'a Document<'a>,
    nodes: &'a [Inline],
    span: Span,
    literals: OnceCell<LiteralRuns>,
}

struct Pair<'a> {
    original: &'a str,
    preferred: &'a str,
    context: Emphasis<'a>,
    left: Option<char>,
    right: Option<char>,
}

impl<'a> EmphasisScope<'a> {
    pub(super) fn new(document: &'a Document<'a>, nodes: &'a [Inline]) -> Self {
        Self {
            document,
            nodes,
            span: Span {
                start: nodes.first().map_or(0, |n| n.span.start),
                end: nodes.last().map_or(0, |n| n.span.end),
            },
            literals: OnceCell::new(),
        }
    }

    pub(super) fn context(&self) -> Emphasis<'_> {
        Emphasis {
            scope: self,
            italic: false,
            strong_adjoins_word: false,
            spelling: Spelling::Check,
        }
    }

    fn preferred(
        &self,
        nodes: &[Inline],
        index: usize,
        children: &[Inline],
        context: Emphasis<'a>,
    ) -> Pair<'a> {
        let node = &nodes[index];
        let source = self.document.source;
        let original = source_marker(source, node);
        let strong = original.len() == 2;
        let (before, after) = neighbors(nodes, index);
        // A first or last child of strikethrough or unresolved brackets still
        // adjoins punctuation inside the enclosing delimiter scope.
        let left = before
            .map_or_else(
                || self.document.text(self.span.start..node.span.start),
                |n| self.document.text(n.span),
            )
            .chars()
            .next_back();
        let right = after
            .map_or_else(
                || self.document.text(node.span.end..self.span.end),
                |n| self.document.text(n.span),
            )
            .chars()
            .next();
        let adjacent = [left, right].map(|ch| ch.map_or(Neighbor::Boundary, neighbor));
        let adjoins_word = adjacent.contains(&Neighbor::Word);
        // GFM treats non-ASCII symbols as word characters, while CommonMark
        // treats them as punctuation. A marker swap may create or lose emphasis.
        let preferred = if adjacent.contains(&Neighbor::Symbol) {
            original
        } else if strong {
            "**"
        } else if children
            .first()
            .is_some_and(|n| matches!(n.kind, InlineKind::Autolink))
        {
            original
        } else if context.italic
            || context.strong_adjoins_word
            || adjoins_word
            || original == "*"
                && node.span.end < self.span.end
                && self.ends_in_autolink_host(children)
        {
            "*"
        } else {
            "_"
        };
        let preferred = if preferred.starts_with('*')
            && original.starts_with('_')
            && self.exposes_trailing_autolink(children)
        {
            original
        } else {
            preferred
        };
        Pair {
            original,
            preferred,
            left,
            right,
            context: Emphasis {
                italic: !strong || context.italic,
                // Only directly nested emphasis consults this flag when choosing its marker.
                strong_adjoins_word: strong
                    && children
                        .iter()
                        .any(|n| matches!(n.kind, InlineKind::Emphasis(_)))
                    && adjoins_word,
                ..context
            },
        }
    }

    // Before the end of the inline input, a closing underscore extends a bare
    // hostname, even across trailing periods that were trimmed from the link.
    fn ends_in_autolink_host(&self, children: &[Inline]) -> bool {
        let link = match children {
            [.., link, tail]
                if matches!(tail.kind, InlineKind::Text)
                    && self.document.text(tail.span).bytes().all(|b| b == b'.') =>
            {
                link
            }
            [.., last] => last,
            [] => return false,
        };
        if !matches!(link.kind, InlineKind::Autolink) {
            return false;
        }
        let link = self.document.text(link.span);
        let host = link
            .split_once("://")
            .filter(|(scheme, _)| scheme.bytes().all(|byte| byte.is_ascii_alphabetic()))
            .map_or(link, |(_, host)| host);
        host.chars()
            .all(|ch| ch.is_alphanumeric() || matches!(ch, '.' | '-' | '_'))
    }

    // Closing underscores can be part of a hostname. Replacing them with
    // asterisks would turn the trailing word into a clickable link.
    fn exposes_trailing_autolink(&self, children: &[Inline]) -> bool {
        let Some(last) = children
            .last()
            .filter(|node| matches!(node.kind, InlineKind::Text))
        else {
            return false;
        };
        let word = self
            .document
            .text(last.span)
            .rsplit(char::is_whitespace)
            .next()
            .unwrap_or_default();
        if !word.contains([':', '.']) {
            return false;
        }
        let doc = parse_document_with_options(
            word,
            ParseOptions {
                dialect: self.document.dialect(),
                ..Default::default()
            },
        );
        let [block] = doc.blocks.as_slice() else {
            return false;
        };
        let BlockKind::Paragraph(nodes) = block.kind else {
            return false;
        };
        doc.inlines(nodes)
            .iter()
            .any(|node| matches!(node.kind, InlineKind::Autolink))
    }

    // Text and escape nodes keep their source spelling. Check a maximal
    // emphasis subtree once, before choosing its delimiters as a unit.
    fn can_normalize(
        &self,
        nodes: &[Inline],
        index: usize,
        children: &[Inline],
        pair: &Pair<'a>,
    ) -> bool {
        let nested = children
            .iter()
            .any(|n| is_pair(n) || matches!(n.kind, InlineKind::Delete(_)));
        if !nested && pair.original == pair.preferred {
            return true;
        }
        let (before, after) = neighbors(nodes, index);
        if [before, after].into_iter().flatten().any(is_pair) {
            return false;
        }
        let (left, right) = (pair.left, pair.right);
        let literals = || {
            self.literals
                .get_or_init(|| LiteralRuns::in_scope(self.document, self.nodes))
        };
        if nested {
            if literals().any() {
                return false;
            }
            let mut parts = Vec::new();
            return self.delimiters(&nodes[index], children, pair, &mut parts)
                && nested_pairs_match(self.document.source, &parts, left, right);
        }

        let mark = pair.marker();
        let text = self.document.text(nodes[index].span);
        let body = &text[pair.original.len()..text.len() - pair.original.len()];
        let (opens, also_closes) = delimiter_flanking(mark, left, body.chars().next());
        if !opens
            || !delimiter_flanking(mark, body.chars().next_back(), right).1
            || also_closes && literals().can_open(mark)
        {
            return false;
        }
        let touches_text = before
            .is_some_and(|n| matches!(n.kind, InlineKind::Text) && is_marker(left))
            || after.is_some_and(|n| matches!(n.kind, InlineKind::Text) && is_marker(right));
        // A lone leftover of the old kind cannot pair. Other splits and
        // merges can change how many markers the next delimiter consumes.
        let inner = LiteralRuns::in_scope(self.document, children);
        if touches_text
            && (left == Some(mark) || right == Some(mark) || !literals().isolated() || inner.any())
        {
            return false;
        }

        !inner.conflicts_with(mark)
    }

    fn delimiters(
        &self,
        node: &Inline,
        children: &[Inline],
        pair: &Pair<'a>,
        parts: &mut Vec<Delimiter>,
    ) -> bool {
        let span = node.span;
        let opening = Delimiter {
            start: span.start,
            width: pair.preferred.len() as u32,
            marker: pair.marker(),
            opens: true,
        };
        parts.push(opening);
        if LiteralRuns::in_scope(self.document, children).any() {
            return false;
        }
        for (i, child) in children.iter().enumerate() {
            match &child.kind {
                InlineKind::Emphasis(inner) | InlineKind::Strong(inner) => {
                    let inner = self.document.inlines(*inner);
                    let pair = self.preferred(children, i, inner, pair.context);
                    if !self.delimiters(child, inner, &pair, parts) {
                        return false;
                    }
                }
                InlineKind::Delete(_) => return false,
                _ => {}
            }
        }
        parts.push(Delimiter {
            start: span.end - opening.width,
            opens: false,
            ..opening
        });
        true
    }
}

#[derive(Clone, Copy)]
struct Delimiter {
    start: u32,
    width: u32,
    marker: char,
    opens: bool,
}

// Every delimiter in this subtree belongs to a known AST pair. A close must
// consume precisely the innermost opening, even when several pairs share a run.
fn nested_pairs_match(
    source: &str,
    mut parts: &[Delimiter],
    left: Option<char>,
    right: Option<char>,
) -> bool {
    struct Opening {
        marker: char,
        width: u32,
        remaining: u32,
        can_close: bool,
        previous: u8,
    }
    let mut openings: Vec<Opening> = Vec::new();
    let mut open_marks = 0;
    let start = parts[0].start;
    while let [first, rest @ ..] = parts {
        let mut end = first.start + first.width;
        let mut len = 1;
        for next in rest {
            if next.start != end || next.marker != first.marker {
                break;
            }
            end += next.width;
            len += 1;
        }
        let (run, rest) = parts.split_at(len);
        parts = rest;
        let before = if first.start == start {
            left
        } else {
            source[..first.start as usize].chars().next_back()
        };
        let after = if parts.is_empty() {
            right
        } else {
            source[end as usize..].chars().next()
        };
        let (can_open, can_close) = delimiter_flanking(first.marker, before, after);
        let width = end - first.start;
        let mut remaining = width;
        for closing in run.iter().take_while(|p| !p.opens) {
            let Some(open) = openings.last_mut() else {
                return false;
            };
            if !can_close
                || open.marker != first.marker
                || !emphasis_runs_match(
                    open.width as usize,
                    open.can_close,
                    width as usize,
                    can_open,
                )
                || open.remaining.min(remaining).min(2) != closing.width
            {
                return false;
            }
            open.remaining -= closing.width;
            remaining -= closing.width;
            if open.remaining == 0 {
                open_marks = open.previous;
                openings.pop();
            }
        }
        if remaining != 0 {
            // A dual-flanking run could close an earlier opener of this kind.
            if !can_open || can_close && open_marks & bit(first.marker) != 0 {
                return false;
            }
            openings.push(Opening {
                marker: first.marker,
                width,
                remaining,
                can_close,
                previous: open_marks,
            });
            open_marks |= bit(first.marker);
        }
    }
    openings.is_empty()
}

impl Pair<'_> {
    fn marker(&self) -> char {
        char::from(self.preferred.as_bytes()[0])
    }
}

fn is_pair(node: &Inline) -> bool {
    matches!(node.kind, InlineKind::Emphasis(_) | InlineKind::Strong(_))
}

fn source_marker<'a>(source: &'a str, node: &Inline) -> &'a str {
    let width = if matches!(node.kind, InlineKind::Strong(_)) {
        2
    } else {
        1
    };
    &span_text(source, node.span)[..width]
}

fn is_marker(ch: Option<char>) -> bool {
    matches!(ch, Some('*' | '_'))
}

fn bit(mark: char) -> u8 {
    if mark == '*' { 1 } else { 2 }
}

fn neighbors(nodes: &[Inline], index: usize) -> (Option<&Inline>, Option<&Inline>) {
    (
        index.checked_sub(1).map(|i| &nodes[i]),
        nodes.get(index + 1),
    )
}
