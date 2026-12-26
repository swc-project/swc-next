//! Index source-ordered regions without allocating a children list per element.
//! Retain text whitespace. Tags and attribute values own their source spans,
//! so the index only needs their structural children and closing markers.
use swc_next_markup_parser::{
    Event, EventKind, ParseOptions, Sink, Span, parse_fragment_with, parse_with, span_text,
};

use crate::{Dialect, K, S};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Region(S),
    Token(K),
}

pub(super) struct Entry {
    pub kind: Kind,
    pub span: Span,
    subtree_len: u32,
    ends_in_text: bool,
    pub damaged: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Node<'t> {
    pub kind: Kind,
    pub span: Span,
    pub ends_in_text: bool,
    pub damaged: bool,
    pub children: &'t [Entry],
}

impl<'t> Node<'t> {
    pub fn text(self, source: &str) -> &str {
        span_text(source, self.span)
    }

    // The requested region or token kind is known at each call site.
    #[inline(always)]
    pub fn find(self, kind: Kind) -> Option<Self> {
        siblings(self.children).find(|n| n.kind == kind)
    }

    pub fn implicitly_closed_before_sibling(self, tag: Self, source: &str) -> bool {
        self.kind == Kind::Region(S::Element(swc_next_markup_parser::Namespace::Html))
            && !self.damaged
            && tag
                .children
                .last()
                .is_some_and(|entry| entry.kind == Kind::Token(K::TagEnd))
            && matches!(
                source.as_bytes()[self.span.end as usize..],
                [b'<', b'a'..=b'z' | b'A'..=b'Z', ..]
            )
    }

    // The index omits tag openers and attribute punctuation. When a
    // name is present, it is the first entry in its region.
    fn leading_token(self, source: &str, kind: K) -> Option<&str> {
        let entry = self.children.first()?;
        (entry.kind == Kind::Token(kind)).then(|| span_text(source, entry.span))
    }

    pub fn tag_name(self, source: &str) -> &str {
        self.leading_token(source, K::TagName).unwrap_or("")
    }

    pub fn attribute_name(self, source: &str) -> Option<&str> {
        self.leading_token(source, K::AttributeName)
    }

    pub fn attribute_value(self) -> Option<Self> {
        siblings(self.children).find(|n| {
            matches!(
                n.kind,
                Kind::Region(S::AttributeValue) | Kind::Token(K::AttributeText)
            )
        })
    }

    pub fn attribute<'a>(self, source: &'a str, name: &str) -> Option<&'a str> {
        self.attribute_matching(source, |key| key.eq_ignore_ascii_case(name))
    }

    pub fn attribute_matching(self, source: &str, matches: impl Fn(&str) -> bool) -> Option<&str> {
        self.named_attributes(source)
            .find(|(name, _)| matches(name))
            .map(|(_, attr)| attr.unquoted_value(source))
    }

    pub fn named_attributes(self, source: &str) -> impl Iterator<Item = (&str, Self)> {
        siblings(self.children).filter_map(move |attr| {
            if !matches!(attr.kind, Kind::Region(S::Attribute | S::Directive)) {
                return None;
            }
            Some((attr.attribute_name(source)?, attr))
        })
    }

    pub fn unquoted_value(self, source: &str) -> &str {
        self.attribute_value()
            .map_or("", |n| unquote(n.text(source)))
    }
}

pub(super) fn unquote(text: &str) -> &str {
    if text.len() >= 2
        && text.starts_with(['\'', '"'])
        && text.as_bytes().first() == text.as_bytes().last()
    {
        &text[1..text.len() - 1]
    } else {
        text
    }
}

pub(super) fn split(nodes: &[Entry]) -> Option<(Node<'_>, &[Entry])> {
    let first = nodes.first()?;
    let (item, rest) = nodes.split_at(first.subtree_len as usize);
    Some((
        Node {
            kind: first.kind,
            span: first.span,
            children: &item[1..],
            ends_in_text: first.ends_in_text,
            damaged: first.damaged,
        },
        rest,
    ))
}

pub(super) fn siblings(mut nodes: &[Entry]) -> impl Iterator<Item = Node<'_>> + Clone {
    std::iter::from_fn(move || {
        let (node, rest) = split(nodes)?;
        nodes = rest;
        Some(node)
    })
}

// Nested regions can outnumber source bytes, even with 32-bit spans.
const MAX_ENTRIES: usize = u32::MAX as usize;

pub(super) fn parse(source: &str, dialect: Dialect, fragment: bool) -> Vec<Entry> {
    let mut index = Index {
        source,
        angular: dialect == Dialect::Angular,
        non_bindable: None,
        nodes: Vec::with_capacity((source.len() / 6).clamp(8, 4096)),
        open: 0,
        depth: 0,
    };
    let options = ParseOptions { dialect };
    if fragment {
        parse_fragment_with(source, options, &mut index);
    } else {
        parse_with(source, options, &mut index);
    }
    if index.nodes.len() == MAX_ENTRIES {
        // Discard the partial index and let the caller preserve the entire source.
        index.nodes.truncate(1);
        let root = &mut index.nodes[0];
        root.span.end = source.len() as u32;
        root.subtree_len = 1;
        root.damaged = true;
    } else {
        debug_assert_eq!(index.open, 0);
    }
    index.nodes
}

struct Index<'a> {
    source: &'a str,
    angular: bool,
    // One-based index of the outermost ngNonBindable element.
    non_bindable: Option<usize>,
    nodes: Vec<Entry>,
    // An open region stores its parent index (one-based) until the subtree ends.
    open: usize,
    depth: usize,
}

fn has_text(source: &str, span: Span) -> bool {
    !source.as_bytes()[span.start as usize..span.end as usize]
        .iter()
        .all(u8::is_ascii_whitespace)
}

impl Sink for Index<'_> {
    // Most parser calls have a known event kind. Specialize the common
    // index updates and discard ignored tokens at the call site.
    #[inline(always)]
    fn event(&mut self, event: Event) {
        if self.nodes.len() == MAX_ENTRIES {
            return;
        }
        // The parser is iterative, but the Doc builder nests layout scopes.
        // Stop at a complete source region before those scopes exhaust the stack.
        const MAX_LAYOUT_DEPTH: usize = 64;
        let span = event.span;
        // Inside ngNonBindable, keep ordinary HTML elements but project
        // control flow and interpolation delimiters back into literal text.
        if self.non_bindable.is_some()
            && matches!(
                event.kind,
                EventKind::Start(S::Block(_)) | EventKind::End(S::Block(_))
            )
        {
            return;
        }
        match event.kind {
            EventKind::Start(kind) => {
                self.depth += 1;
                self.nodes.push(Entry {
                    kind: Kind::Region(kind),
                    span,
                    subtree_len: self.open as u32,
                    ends_in_text: false,
                    damaged: self.depth == MAX_LAYOUT_DEPTH,
                });
                self.open = self.nodes.len();
            }
            EventKind::End(kind) => self.finish_region(kind, span.end),
            EventKind::Token(
                K::Bom
                | K::Whitespace
                | K::TagOpen
                | K::Equals
                | K::Quote
                | K::AttributeText
                | K::FrontMatterFence,
            ) => {}
            EventKind::Token(kind) => {
                let text = matches!(
                    kind,
                    K::Entity | K::Comment | K::Cdata | K::Rcdata | K::RawText
                ) || kind == K::Text && has_text(self.source, span);
                if text {
                    self.nodes[self.open - 1].ends_in_text = true;
                }
                self.nodes.push(Entry {
                    kind: Kind::Token(kind),
                    span,
                    subtree_len: 1,
                    ends_in_text: text,
                    damaged: kind == K::Invalid,
                });
            }
            EventKind::Error(_) => self.nodes[self.open - 1].damaged = true,
        }
    }
}

impl Index<'_> {
    // At most call sites the parser knows which region is closing.
    #[inline(always)]
    fn finish_region(&mut self, kind: S, end: u32) {
        self.depth -= 1;
        let closing = self.open;
        let subtree_len = self.nodes.len() + 1 - self.open;
        let node = &mut self.nodes[closing - 1];
        self.open = node.subtree_len as usize;
        node.span.end = end;
        node.subtree_len = subtree_len as u32;

        let project = self.non_bindable.is_some() || self.angular && kind == S::StartTag;
        let text = if node.damaged || project {
            self.project_or_recover(closing, kind)
        } else {
            node.ends_in_text
        };
        // Cache the last visible descendant while unwinding. A chain
        // of nested inline elements must not rescan its descendants.
        if matches!(
            kind,
            S::Element(_) | S::Interpolation | S::Expansion | S::Block(_)
        ) {
            self.nodes[self.open - 1].ends_in_text = text;
        }
    }

    // Keep Angular projection and error propagation shared across region kinds.
    fn project_or_recover(&mut self, closing: usize, kind: S) -> bool {
        let (parents, children) = self.nodes.split_at_mut(closing);
        let node = &mut parents[closing - 1];
        if self.non_bindable.is_some() {
            if self.non_bindable == Some(closing) {
                self.non_bindable = None;
            } else if kind == S::AttributeValue {
                // Only descendants inherit ngNonBindable. The declaring
                // element's own attributes have already been indexed.
                node.kind = Kind::Token(K::AttributeText);
            } else if matches!(
                kind,
                S::BlockHeader | S::BlockEnd | S::LetDeclaration | S::Interpolation | S::Expansion
            ) {
                node.kind = Kind::Token(K::Text);
                // Projected tokens use the same visibility rule as ordinary text.
                node.ends_in_text = has_text(self.source, node.span);
            }
        } else if kind == S::StartTag
            && self.angular
            && children.iter().any(|entry| {
                entry.kind == Kind::Token(K::AttributeName)
                    && span_text(self.source, entry.span).eq_ignore_ascii_case("ngNonBindable")
            })
        {
            self.non_bindable = Some(self.open);
        }
        // An invalid attribute can change where a tag and its body start.
        // Keep that element intact, but still format its siblings.
        let invalidate = node.damaged
            && matches!(
                node.kind,
                Kind::Region(
                    S::AttributeValue
                        | S::Attribute
                        | S::Directive
                        | S::StartTag
                        | S::EndTag
                        | S::BlockHeader
                        | S::BlockEnd
                )
            );
        let text = node.ends_in_text || node.kind == Kind::Token(K::Text);
        if invalidate {
            parents[self.open - 1].damaged = true;
        }
        text
    }
}
