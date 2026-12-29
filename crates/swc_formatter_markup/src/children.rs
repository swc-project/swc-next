//! A line break between inline siblings creates a space in rendered text.
//! Decide whether it is legal from both neighbors and the original gap.
mod content;
mod display;
mod range;
mod sections;

use super::*;
pub(super) use content::{Edge, Layout};
use swc_next_markup_parser::{BlockKind, span_text};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Flow {
    Root,
    Fragment,
    Element,
    Control,
    List,
    Icu,
}

#[derive(Clone, Copy)]
struct Child<'t> {
    node: Node<'t>,
    block: bool,
    verbatim: bool,
    position: Position<'t>,
}

impl Child<'_> {
    fn text_like(self) -> bool {
        matches!(
            self.node.kind,
            T(K::Text | K::Rcdata | K::Comment | K::Cdata | K::Entity)
        )
    }

    fn name(self, source: &str) -> &str {
        if matches!(self.node.kind, R(S::Element(_))) {
            split(self.node.children).unwrap().0.tag_name(source)
        } else {
            ""
        }
    }

    fn surrounded(self, source: &str) -> bool {
        source[..self.node.span.start as usize]
            .trim_end_matches([' ', '\t'])
            .ends_with(['\r', '\n'])
            && source[self.node.span.end as usize..]
                .trim_start_matches([' ', '\t'])
                .starts_with(['\r', '\n'])
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Tail<'a> {
    #[default]
    None,
    Text(&'a str),
    Marker,
    Hug,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Gap {
    #[default]
    None,
    Space,
    Line,
    Soft,
    Hard,
    Blank,
    Tag,
    HardTag,
    ConditionalEnd,
}

impl Gap {
    fn write(self, w: &mut Writer<'_>) {
        match self {
            Self::None | Self::ConditionalEnd => {}
            Self::Space => w.space(),
            Self::Line => w.line(),
            Self::Tag | Self::Soft => w.soft_line(),
            Self::Hard | Self::HardTag => w.hard_line(),
            Self::Blank => {
                w.hard_line();
                w.hard_line();
            }
        }
    }

    fn breakable(self) -> bool {
        matches!(self, Self::Line | Self::Tag)
    }
}

/// Whitespace in the source, ordered by the strongest boundary present.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Whitespace {
    None,
    Space,
    Line,
    Blank,
}

impl Whitespace {
    fn from_source(gap: &str) -> Self {
        if gap.is_empty() {
            return Self::None;
        }
        let gap = gap.trim_start_matches([' ', '\t']);
        let Some(rest) = gap
            .strip_prefix("\r\n")
            .or_else(|| gap.strip_prefix(['\r', '\n']))
        else {
            return Self::Space;
        };
        if rest
            .trim_start_matches([' ', '\t'])
            .starts_with(['\r', '\n'])
        {
            Self::Blank
        } else {
            Self::Line
        }
    }
}

impl Node<'_> {
    pub(super) fn comment(self, source: &str) -> Option<&str> {
        if self.kind != T(K::Comment) {
            return None;
        }
        Some(
            self.text(source)
                .strip_prefix("<!--")?
                .strip_suffix("-->")?
                .trim(),
        )
    }
}

impl<'a> Formatter<'a, '_> {
    pub(super) fn root(
        &self,
        root: Node<'_>,
        fragment: bool,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        if !fragment && self.dialect() == Dialect::Svelte {
            return w.group(false, |w| self.svelte_sections(root.children, w));
        }
        let flow = if fragment { Flow::Fragment } else { Flow::Root };
        w.group(false, |w| self.children(root.children, flow, Tail::None, w))
    }

    pub(super) fn control_children(
        &self,
        nodes: &[syntax::Entry],
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        if self.preserve_whitespace {
            return self.preformatted_children(nodes, w);
        }
        let Some((first, _)) = split(nodes) else {
            return Ok(());
        };
        let last = siblings(nodes).last().unwrap();
        // Branch delimiters are invisible in rendered text. A break just
        // inside a branch must not separate neighboring inline content.
        if first.span == last.span && first.text(self.source).trim_ascii().is_empty() {
            if self.dialect() != Dialect::Angular {
                w.space();
            }
            return Ok(());
        }
        let angular = self.dialect() == Dialect::Angular;
        let inline = !angular
            && !self.source[first.span.start as usize..last.span.end as usize]
                .contains(['\r', '\n']);
        let boundary = if inline { Gap::Line } else { Gap::Hard };
        w.indent(|w| {
            if angular || first.text(self.source).starts_with(space) {
                boundary.write(w);
            }
            self.children(nodes, Flow::Control, Tail::None, w)
        })?;
        if angular || last.text(self.source).ends_with(space) {
            boundary.write(w);
        }
        Ok(())
    }

    fn inline_word(&self, node: Node<'_>) -> bool {
        let mut children = siblings(node.children);
        let Some(open) = children.next() else {
            return false;
        };
        let name = open.tag_name(self.source);
        if open.span.end - open.span.start != name.len() as u32 + 2
            || self.html_document && name.as_bytes().iter().any(u8::is_ascii_uppercase)
            || self
                .display(name, Namespace::Html, Position::default())
                .block()
        {
            return false;
        }
        let Some(body) = children.next() else {
            return false;
        };
        body.kind == T(K::Text)
            && !has_space(body.text(self.source))
            && children.next().is_some_and(|end| {
                end.kind == R(S::EndTag)
                    && end.tag_name(self.source) == name
                    && end.span.end - end.span.start == name.len() as u32 + 3
            })
    }

    // Keep a single lookahead for the boundary shared by adjacent children.
    // Whitespace-only text remains available in the source gap.
    fn visible<'t>(
        &'t self,
        mut nodes: &'t [syntax::Entry],
        flow: Flow,
    ) -> impl Iterator<Item = Child<'t>> + Clone + 't {
        let mut previous = None;
        std::iter::from_fn(move || {
            loop {
                let (mut node, rest) = split(nodes)?;
                nodes = rest;
                if self.html_layout()
                    && matches!(node.kind, T(K::Text | K::Entity | K::Rcdata))
                    && !node.damaged
                {
                    // An entity or an unspaced inline word belongs to the same
                    // fill entry as the surrounding punctuation.
                    while let Some((next, tail)) = split(nodes) {
                        if next.damaged {
                            break;
                        }
                        if matches!(next.kind, T(K::Text | K::Entity | K::Rcdata)) {
                            node.span.end = next.span.end;
                            node.kind = T(K::Text);
                            nodes = tail;
                            continue;
                        }
                        if !matches!(next.kind, R(S::Element(Namespace::Html)))
                            || node.text(self.source).ends_with(space)
                        {
                            break;
                        }
                        let Some((text, rest)) = split(tail) else {
                            break;
                        };
                        if text.damaged
                            || text.kind != T(K::Text)
                            || text.text(self.source).starts_with(space)
                            || !self.inline_word(next)
                        {
                            break;
                        }
                        node.span.end = text.span.end;
                        node.kind = T(K::Text);
                        nodes = rest;
                    }
                }
                if matches!(node.kind, T(K::Text | K::Rcdata)) {
                    let text = node.text(self.source);
                    let left = text.trim_ascii_start();
                    let trimmed = left.trim_ascii_end();
                    if trimmed.is_empty() {
                        continue;
                    }
                    node.span.start += (text.len() - left.len()) as u32;
                    node.span.end = node.span.start + trimmed.len() as u32;
                }
                let comment = previous;
                let mut current_comment = node.comment(self.source);
                let mut verbatim = node.damaged || comment == Some("prettier-ignore");
                if (self.dialect() != Dialect::Svelte || flow == Flow::Root)
                    && current_comment == Some("prettier-ignore-start")
                {
                    verbatim = true;
                    while let Some((next, rest)) = split(nodes) {
                        nodes = rest;
                        node.span.end = next.span.end;
                        if next.comment(self.source) == Some("prettier-ignore-end") {
                            break;
                        }
                    }
                    current_comment = node.comment(self.source);
                }
                previous = current_comment;
                let position = Position {
                    top: flow == Flow::Root,
                    comment,
                    ..Position::default()
                };
                return Some(Child {
                    node,
                    position,
                    verbatim,
                    block: self.block_child(node, position),
                });
            }
        })
    }

    pub(super) fn conditional_children(
        &self,
        nodes: &[syntax::Entry],
        borrow_end: bool,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        self.children(
            nodes,
            Flow::Element,
            if borrow_end { Tail::Marker } else { Tail::None },
            w,
        )
    }

    pub(super) fn case_children(
        &self,
        nodes: &[syntax::Entry],
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        self.children(nodes, Flow::Icu, Tail::None, w)
    }

    fn children(
        &self,
        nodes: &[syntax::Entry],
        flow: Flow,
        tail: Tail<'a>,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        self.write_children(self.visible(nodes, flow), flow, tail, w)
    }

    fn write_children<'t>(
        &self,
        mut children: impl Iterator<Item = Child<'t>>,
        flow: Flow,
        tail: Tail<'a>,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let mut next = children.next();
        let mut previous = None;
        let mut before = Gap::None;
        let mut previous_group = None;
        while let Some(mut child) = next {
            if flow == Flow::Fragment && previous.is_none() && child.node.span.start != 0 {
                w.space();
            }
            next = children.next();
            if self.html_layout() {
                let after = next.map_or(Gap::None, |next| self.html_gap(child, next, flow));
                child.position.marker = if matches!(after, Gap::Tag | Gap::HardTag)
                    || next.is_none() && tail == Tail::Marker
                {
                    EndMarker::Deferred
                } else if next.is_none() && tail == Tail::Hug {
                    EndMarker::Attached
                } else {
                    EndMarker::Own
                };
                if flow == Flow::Icu && child.node.kind == R(S::Interpolation) {
                    child.verbatim = true;
                }
                let group_after = after.breakable() && !child.text_like() && flow != Flow::List;
                let leading = before.breakable()
                    && previous.is_some_and(Child::text_like)
                    && !child.text_like()
                    && flow != Flow::List;
                let current_group = (group_after && next.is_some_and(|n| !n.text_like()))
                    .then(|| w.next_group_id());
                let outer = (leading || previous_group.is_some())
                    .then(|| w.begin_group(false.into(), None));
                if leading {
                    before.write(w);
                }
                if let Some(id) = previous_group {
                    // Either side may need to break. A line already emitted
                    // by the previous child must not be emitted a second time.
                    let (empty, ()) = w.record_with_value(|_| Ok::<_, EmbeddedError>(()))?;
                    let (line, ()) = w.record_with_value(|w| {
                        w.soft_line();
                        Ok::<_, EmbeddedError>(())
                    })?;
                    w.if_break_doc(
                        swc_next_formatter_core::ConditionTarget::Group(id),
                        empty,
                        line,
                    );
                }
                if matches!(before, Gap::Tag | Gap::HardTag) {
                    w.text(">");
                }
                let inner = group_after.then(|| w.begin_group(false.into(), current_group));
                if let Tail::Text(name) = tail
                    && next.is_none()
                {
                    words(child.node.text(self.source), Some(name), w);
                } else {
                    self.child(child, after, w)?;
                }
                if group_after {
                    after.write(w);
                }
                if let Some(group) = inner {
                    w.end_group(group);
                }
                if let Some(group) = outer {
                    w.end_group(group);
                }
                if !group_after
                    && !(after.breakable()
                        && child.text_like()
                        && next.is_some_and(|n| !n.text_like())
                        && flow != Flow::List)
                {
                    after.write(w);
                }
                before = after;
                previous_group = current_group;
            } else {
                if self.dialect() == Dialect::Astro
                    && next.is_some_and(|following| {
                        following.node.kind == T(K::Text)
                            && following.node.span.start == child.node.span.end
                    })
                {
                    child.position.marker = EndMarker::Attached;
                }
                if let Some(prev) = previous
                    && self.dialect() == Dialect::Svelte
                    && prev.text_like()
                    && child.node.find(R(S::StartTag)).is_some_and(|tag| {
                        !siblings(tag.children)
                            .any(|n| matches!(n.kind, R(S::Attribute | S::Directive)))
                    })
                    && !child.block
                    && matches!(child.node.kind, R(S::Element(_)))
                    && prev.node.span.end < child.node.span.start
                    && !span_text(self.source, prev.node.span.end..child.node.span.start)
                        .contains(['\r', '\n'])
                {
                    w.group(false, |w| {
                        w.line();
                        self.child(child, Gap::None, w)
                    })?;
                } else {
                    if let Some(prev) = previous {
                        let gap = span_text(self.source, prev.node.span.end..child.node.span.start);
                        self.between(prev, child, flow, Whitespace::from_source(gap), w);
                    }
                    self.child(child, Gap::None, w)?;
                }
            }
            previous = Some(child);
        }
        if flow == Flow::Fragment
            && previous.is_some_and(|p| p.node.span.end as usize != self.source.len())
        {
            w.space();
        }
        Ok(())
    }

    fn child(&self, child: Child<'_>, after: Gap, w: &mut Writer<'a>) -> Result<(), EmbeddedError> {
        let node = child.node;
        if child.verbatim {
            let raw = node.text(self.source);
            // Recovery can consume the gap before an ancestor closes.
            // Only the enclosing layout should emit that indentation.
            let raw = if node.damaged && node.span.end as usize != self.source.len() {
                raw.trim_ascii_end()
            } else if node.damaged && !self.context.is_embedded() {
                raw
            } else {
                raw.trim_end_matches(['\r', '\n'])
            };
            w.literal_text(raw);
        } else {
            match node.kind {
                R(S::Element(_)) => self.element(node, child.position, w)?,
                R(S::Interpolation) => self.write_interpolation(node, after.breakable(), w)?,
                R(S::SpecialTag) if self.dialect() == Dialect::Svelte => {
                    if !self.svelte_declaration(node.text(self.source), w)? {
                        w.literal_text(node.text(self.source));
                    }
                }
                R(S::Block(_)) if self.dialect() == Dialect::Svelte => {
                    w.group(false, |w| self.control(node, false, w))?
                }
                R(S::Block(_)) => self.control(node, after == Gap::Space, w)?,
                R(S::FrontMatter) => self.astro_header(node, w)?,
                R(S::LetDeclaration) => self.let_declaration(node, w)?,
                R(S::Expansion) => self.expansion(node, w)?,
                R(S::ExpansionCase) => self.expansion_case(node, w)?,
                T(K::Text | K::Rcdata) => words(node.text(self.source), None, w),
                T(K::Comment)
                    if self.html_layout() && node.text(self.source).starts_with("<!--[if ") =>
                {
                    self.conditional_comment(
                        node.text(self.source),
                        after == Gap::ConditionalEnd,
                        w,
                    )?;
                }
                T(K::Doctype) if self.dialect() == Dialect::Astro => {
                    astro::doctype(node.text(self.source), w)
                }
                T(K::Doctype) if self.html_layout() => html::doctype(node.text(self.source), w),
                T(K::ProcessingInstruction | K::Doctype) if self.dialect() == Dialect::Xml => {
                    xml::declaration(node.text(self.source), w);
                }
                _ => w.literal_text(node.text(self.source)),
            }
        }
        Ok(())
    }

    fn html_gap(&self, prev: Child<'_>, next: Child<'_>, flow: Flow) -> Gap {
        let gap = span_text(self.source, prev.node.span.end..next.node.span.start);
        if gap.is_empty()
            && prev.node.kind == T(K::Comment)
            && prev.node.text(self.source).ends_with("]><!-->")
            && matches!(next.node.kind, R(S::Element(_)))
        {
            // Keep a revealed conditional attached to the following tag.
            // When it spans several opening tags, strict mode only allows
            // a line break inside the comment itself.
            let closed = split(next.node.children)
                .and_then(|(_, body)| split(body))
                .is_some_and(|(n, _)| {
                    n.kind == T(K::Comment) && n.text(self.source) == "<!--<![endif]-->"
                });
            if closed {
                return Gap::None;
            }
            if self.options.html_whitespace_sensitivity == HtmlWhitespaceSensitivity::Strict {
                return Gap::ConditionalEnd;
            }
        }
        if prev.node.kind == R(S::LetDeclaration)
            && next.node.kind == T(K::Text)
            && !gap.contains("\n\n")
        {
            return if gap.is_empty() {
                Gap::None
            } else {
                Gap::Space
            };
        }
        if (prev.node.kind == R(S::LetDeclaration) || next.node.kind == R(S::LetDeclaration))
            && !gap.contains(['\n', '\r'])
            && !prev.block
            && !next.block
        {
            return if gap.is_empty() {
                Gap::None
            } else {
                Gap::Space
            };
        }
        if !prev.verbatim
            && matches!(
                (prev.node.kind, next.node.kind),
                (
                    R(S::Block(BlockKind::If | BlockKind::ElseIf)),
                    R(S::Block(BlockKind::Else | BlockKind::ElseIf))
                ) | (R(S::Block(BlockKind::For)), R(S::Block(BlockKind::Empty)))
                    | (
                        R(S::Block(
                            BlockKind::Defer
                                | BlockKind::Boundary
                                | BlockKind::Loading
                                | BlockKind::Placeholder
                                | BlockKind::Error
                        )),
                        R(S::Block(
                            BlockKind::Loading | BlockKind::Placeholder | BlockKind::Error
                        ))
                    )
            )
        {
            return Gap::Space;
        }
        if gap
            .split_once('\n')
            .is_some_and(|(_, rest)| rest.contains('\n'))
        {
            return Gap::Blank;
        }
        if gap.is_empty() && prev.node.kind == T(K::Doctype) && !next.block && flow == Flow::Root {
            return Gap::Soft;
        }
        if prev.block
            || next.block
            || (flow == Flow::List
                && !matches!(
                    self.options.html_whitespace_sensitivity,
                    HtmlWhitespaceSensitivity::Strict
                ))
            || flow == Flow::Control && gap.contains(['\n', '\r'])
        {
            return Gap::Hard;
        }
        if self.options.html_whitespace_sensitivity == HtmlWhitespaceSensitivity::Ignore
            && (prev.node.kind == T(K::Comment) || next.node.kind == T(K::Comment))
        {
            return Gap::Hard;
        }
        if gap.is_empty() {
            if !prev.verbatim
                && matches!(prev.node.kind, R(S::Element(_)))
                && (siblings(prev.node.children)
                    .last()
                    .is_some_and(|n| n.kind == R(S::EndTag))
                    || split(prev.node.children).is_some_and(|(tag, _)| {
                        prev.node.implicitly_closed_before_sibling(tag, self.source)
                    }))
            {
                // A nested run of adjacent end tags shares its last marker.
                // Break there when the nested text has no legal boundary.
                let body = siblings(prev.node.children)
                    .filter(|n| !matches!(n.kind, R(S::StartTag | S::EndTag)));
                if body.last().is_some_and(|n| {
                    n.ends_in_text && matches!(n.kind, R(S::Element(_))) && !n.damaged
                }) && (prev.name(self.source) == "pre"
                    || self.options.html_whitespace_sensitivity
                        == HtmlWhitespaceSensitivity::Strict
                    || !prev.block
                        && !matches!(
                            prev.name(self.source),
                            "button" | "video" | "object" | "select"
                        ))
                {
                    return Gap::HardTag;
                }
                return Gap::Tag;
            }
            return Gap::None;
        }
        let is_tag = |name: &str, tag: &str| {
            if self.html_document {
                name.eq_ignore_ascii_case(tag)
            } else {
                name == tag
            }
        };
        let break_around = |name: &str| is_tag(name, "script") || is_tag(name, "select");
        let prev_name = prev.name(self.source);
        if matches!(prev.node.kind, T(K::Comment))
            || matches!(next.node.kind, T(K::Comment))
            || is_tag(prev_name, "br")
            || break_around(prev_name)
            || break_around(next.name(self.source))
            || prev.surrounded(self.source)
            || next.surrounded(self.source)
            || flow == Flow::Root && gap.contains(['\r', '\n'])
        {
            return Gap::Hard;
        }
        Gap::Line
    }

    fn between(
        &self,
        prev: Child<'_>,
        next: Child<'_>,
        flow: Flow,
        gap: Whitespace,
        w: &mut Writer<'a>,
    ) {
        if self.dialect() == Dialect::Xml {
            w.hard_line();
            return;
        }
        if prev.node.kind == R(S::FrontMatter) {
            w.hard_line();
            w.hard_line();
            return;
        }
        if self.dialect() == Dialect::Svelte
            && gap == Whitespace::None
            && (matches!(prev.node.kind, R(S::Block(_)))
                || matches!(next.node.kind, R(S::Block(_))))
        {
            return;
        }
        if matches!(prev.node.kind, R(S::Block(_)))
            && matches!(
                next.node.kind,
                R(S::Block(
                    BlockKind::Else
                        | BlockKind::ElseIf
                        | BlockKind::Empty
                        | BlockKind::Error
                        | BlockKind::Placeholder
                        | BlockKind::Loading
                ))
            )
        {
            w.space();
            return;
        }
        if gap == Whitespace::None
            && (matches!(prev.node.kind, R(S::Block(_))) && !next.block
                || matches!(next.node.kind, R(S::Block(_))) && !prev.block)
        {
            return;
        }
        let newline = matches!(gap, Whitespace::Line | Whitespace::Blank);
        let blank = gap == Whitespace::Blank;
        let comment = prev.node.kind == T(K::Comment) || next.node.kind == T(K::Comment);
        let elements = matches!(prev.node.kind, R(S::Element(_)))
            && matches!(next.node.kind, R(S::Element(_)));
        if self.dialect() == Dialect::Svelte
            && elements
            && gap == Whitespace::Space
            && !prev.block
            && !next.block
            && flow == Flow::Root
        {
            w.space();
            return;
        }
        if self.dialect() == Dialect::Svelte
            && matches!(prev.node.kind, T(K::Text))
            && next.node.kind == R(S::Interpolation)
            && gap == Whitespace::Space
        {
            w.space();
            return;
        }
        if blank
            || comment
                && (gap != Whitespace::None
                    || self.options.html_whitespace_sensitivity
                        == HtmlWhitespaceSensitivity::Ignore)
            || prev.block
            || next.block
            || newline
                && (self.dialect() == Dialect::Svelte
                    || matches!(flow, Flow::Root | Flow::Control)
                    || matches!(prev.node.kind, R(S::Element(_)))
                        && matches!(next.node.kind, R(S::Element(_)))
                    || self.dialect() == Dialect::Astro
                        && prev.node.kind == R(S::Interpolation)
                        && (next.node.kind == R(S::Interpolation)
                            || astro::explicit_gap(prev.node.text(self.source)).is_some()))
        {
            w.hard_line();
            if blank {
                w.hard_line();
            }
        } else if gap != Whitespace::None {
            if matches!(prev.node.kind, R(S::Element(_)))
                && matches!(next.node.kind, R(S::Element(_)))
            {
                w.line();
            } else {
                w.group(false, |w| w.line());
            }
        }
    }
}

pub(super) fn words<'a>(text: &'a str, end: Option<&'a str>, w: &mut Writer<'a>) {
    let last_word = |w: &mut Writer<'a>, value: &'a str| {
        w.text(value);
        if let Some(name) = end {
            w.text("</");
            w.text(name);
        }
    };
    if !has_space(text) {
        last_word(w, text);
        return;
    }
    w.fill(|w| {
        let mut words = text.split_ascii_whitespace();
        let Some(last) = words.next_back() else {
            return;
        };
        for word in words {
            w.fill_entry(|w| w.text(word));
            w.fill_entry(Writer::line);
        }
        w.fill_entry(|w| last_word(w, last));
    });
}
