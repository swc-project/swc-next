//! The two content edges of an element own its line breaks. When a break
//! would add visible whitespace, keep it inside the nearest tag instead.
use super::*;
use display::Display;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Edge {
    #[default]
    None,
    Soft,
    Space,
    Fixed,
    AstroLeading,
    AstroTrailing,
    // Keep the delimiter attached to the text to avoid inserting a space.
    Tag,
}

impl Edge {
    pub fn write(self, hug: Option<GroupId>, w: &mut Writer<'_>) {
        match self {
            Self::None => {}
            Self::Space => w.line(),
            Self::Fixed => w.space(),
            Self::AstroLeading | Self::AstroTrailing => {
                if self == Self::AstroLeading {
                    w.soft_line();
                }
                w.if_break("{\" \"}");
                w.line();
            }
            Self::Soft | Self::Tag => match hug {
                Some(group) => w.soft_line_if_break(group),
                None => w.soft_line(),
            },
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Layout {
    pub child_marker: Option<&'static str>,
    pub close_in_text: bool,
    pub leading: Edge,
    pub trailing: Edge,
    pub hug: Option<GroupId>,
    pub force: bool,
    pub dangling: bool,
    hug_end: bool,
    list: bool,
}

impl<'a> Formatter<'a, '_> {
    // Preserved text owns both gaps. Any discretionary break must stay
    // inside a tag, including the two brackets hugging a Svelte title.
    pub(crate) fn svelte_preformatted_layout(
        &self,
        name: &str,
        nodes: &[syntax::Entry],
        contents: &str,
        position: Position<'_>,
    ) -> Layout {
        let mut layout = Layout::default();
        let nested = position.preformatted
            && !contents.starts_with(space)
            && siblings(nodes)
                .any(|n| n.kind == T(K::Text) && n.text(self.source).contains(['\r', '\n']));
        if nested
            || (name == "title" || self.preserve_whitespace)
                && !contents.starts_with(space)
                && !contents.is_empty()
        {
            layout.leading = Edge::Tag;
        }
        if name != "pre" && !nested && !contents.ends_with(space) {
            layout.trailing = Edge::Tag;
        }
        layout
    }

    pub(crate) fn content_layout(
        &self,
        element: (Namespace, &'a str),
        nodes: &[syntax::Entry],
        contents: &'a str,
        position: Position<'_>,
        w: &mut Writer<'a>,
    ) -> Layout {
        let (ns, name) = element;
        let display = self.display(name, ns, position);
        let sensitive = display == Display::Inline;
        let html = self.html_layout();
        let mut children = siblings(nodes).filter(|n| match n.kind {
            // The index excludes blank text from visible descendants.
            // RCDATA counts as a text boundary even when it is all whitespace.
            T(K::Text) => n.ends_in_text,
            T(K::Rcdata) => !n.text(self.source).trim_ascii_start().is_empty(),
            _ => true,
        });
        let Some(first) = children.next() else {
            let dangling = matches!(display, Display::Inline | Display::Hidden)
                && !contents.is_empty()
                && (self.dialect() != Dialect::Astro || !contents.contains(['\r', '\n']));
            let leading = if html && dangling && position.marker == EndMarker::Deferred {
                Edge::Tag
            } else {
                Edge::None
            };
            return Layout {
                dangling,
                leading,
                ..Layout::default()
            };
        };
        let mut last = first;
        let mut structural = false;
        let mut has_comment = false;
        for n in std::iter::once(first).chain(children) {
            last = n;
            has_comment |= n.kind == T(K::Comment);
            structural |= match n.kind {
                R(S::Block(_) | S::LetDeclaration) => true,
                R(S::Element(_)) if self.dialect() != Dialect::Svelte => {
                    siblings(n.children).any(|child| {
                        matches!(
                            child.kind,
                            R(S::Element(_) | S::Block(_) | S::Interpolation | S::Expansion)
                                | T(K::Comment | K::Cdata)
                        )
                    })
                }
                _ => false,
            };
        }
        let single = first.span == last.span;
        let multiline_child = single
            && !matches!(first.kind, T(K::Text | K::Rcdata | K::Entity))
            && self.dialect() != Dialect::Astro
            && contents
                .trim_start_matches([' ', '\t'])
                .starts_with(['\r', '\n'])
            && (!sensitive
                || contents
                    .trim_end_matches([' ', '\t'])
                    .ends_with(['\r', '\n']));
        let list = html
            && (matches!(name, "html" | "head" | "ul" | "ol" | "select")
                || display == Display::Table);
        let slot = self.dialect() == Dialect::Astro
            && first
                .find(R(S::StartTag))
                .is_some_and(|tag| tag.tag_name(self.source) == "slot");
        let fragment = matches!(name, "" | "Fragment");
        let force = self.dialect() == Dialect::Astro
            && (slot || fragment && matches!(first.kind, R(S::Element(_))))
            || self.dialect() == Dialect::Svelte && name == "svelte:head"
            || list
            || multiline_child
            || (html || display.block()) && structural
            || (html && matches!(name.rsplit(':').next(), Some("body" | "script" | "style")))
            || (position.top && self.dialect() == Dialect::Vue && name == "template")
            || !html
                && display.block()
                && matches!(
                    name,
                    "html"
                        | "head"
                        | "body"
                        | "ul"
                        | "ol"
                        | "table"
                        | "thead"
                        | "tbody"
                        | "tr"
                        | "select"
                        | "optgroup"
                        | "dl"
                );
        let edge = |child: Node<'_>, gap| {
            if self.dialect() == Dialect::Astro {
                return Edge::Soft;
            }
            if self.dialect() == Dialect::Svelte {
                if self.options.html_whitespace_sensitivity == HtmlWhitespaceSensitivity::Strict {
                    return if gap { Edge::Space } else { Edge::Tag };
                }
                return if sensitive && gap {
                    Edge::Space
                } else {
                    Edge::Soft
                };
            }
            if !sensitive
                || matches!(child.kind, R(S::Block(_)))
                || html
                    && matches!(child.kind, R(S::Element(_)))
                    && child.find(R(S::StartTag)).is_some_and(|tag| {
                        matches!(
                            tag.tag_name(self.source),
                            "pre" | "textarea" | "listing" | "xmp"
                        )
                    })
            {
                Edge::Soft
            } else if gap {
                Edge::Space
            } else if html {
                Edge::Tag
            } else {
                Edge::None
            }
        };
        let leading = if position.comment.is_some_and(|s| s.starts_with("[if "))
            && first.kind == T(K::Comment)
            && contents.starts_with("<!--<![endif]-->")
        {
            Edge::None
        } else {
            edge(first, contents.starts_with(space))
        };
        let trailing = if last.kind == T(K::Comment)
            && last
                .text(self.source)
                .trim_end_matches("-->")
                .trim_end_matches([' ', '\t'])
                .ends_with(['\r', '\n'])
            && html
            && !contents.ends_with(space)
        {
            Edge::None
        } else if position.marker == EndMarker::Deferred {
            if sensitive && contents.ends_with(space) {
                Edge::Fixed
            } else {
                Edge::None
            }
        } else {
            edge(last, contents.ends_with(space))
        };
        let (leading, trailing) =
            if self.dialect() == Dialect::Astro && (sensitive && !fragment || single && slot) {
                astro::content_edges(contents, position.marker == EndMarker::Attached)
            } else {
                (leading, trailing)
            };
        let hug = (single
            && matches!(first.kind, R(S::Interpolation | S::Expansion))
            && leading == Edge::Tag
            && trailing == Edge::Tag)
            .then(|| w.next_group_id());
        let child_marker = if html
            && trailing == Edge::Tag
            && !last.damaged
            && !last.ends_in_text
            && matches!(last.kind, R(S::Element(_)))
            && !has_comment
        {
            match siblings(last.children).last().map(|child| child.kind) {
                Some(R(S::EndTag)) => Some(">"),
                Some(R(S::StartTag))
                    if last.children.last().is_some_and(|entry| {
                        matches!(entry.kind, T(K::VoidTagEnd | K::SelfClosingTagEnd))
                    }) =>
                {
                    Some("/>")
                }
                _ => None,
            }
        } else {
            None
        };
        let close_in_text = html
            && trailing == Edge::Tag
            && !last.damaged
            && matches!(last.kind, T(K::Text | K::Rcdata))
            && has_space(last.text(self.source))
            && !has_comment;
        let hug_end =
            position.marker == EndMarker::Deferred && sensitive && !contents.ends_with(space);
        Layout {
            leading,
            trailing,
            hug_end,
            force,
            hug,
            list,
            dangling: false,
            child_marker,
            close_in_text,
        }
    }

    pub(crate) fn element_children(
        &self,
        nodes: &[syntax::Entry],
        layout: Layout,
        end: Option<&'a str>,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        if layout.dangling {
            if layout.leading == Edge::Tag {
                w.soft_line();
                w.text("> ");
                return Ok(());
            }
            w.line();
            return Ok(());
        }
        let write = |w: &mut Writer<'a>| {
            layout.leading.write(layout.hug, w);
            if layout.leading == Edge::Tag {
                w.text(">");
            }
            // The edges already own the surrounding whitespace. A lone text
            // node has no sibling gap or inline element to merge into it.
            if let [entry] = nodes
                && !entry.damaged
                && matches!(entry.kind, T(K::Text | K::Rcdata))
            {
                let text = span_text(self.source, entry.span).trim_ascii();
                if !text.is_empty() {
                    let name = if layout.close_in_text { end } else { None };
                    words(text, name, w);
                }
                return Ok(());
            }
            let tail = if layout.child_marker.is_some() {
                Tail::Marker
            } else if layout.hug_end {
                Tail::Hug
            } else if layout.close_in_text {
                end.map_or(Tail::None, Tail::Text)
            } else {
                Tail::None
            };
            self.children(
                nodes,
                if layout.list {
                    Flow::List
                } else {
                    Flow::Element
                },
                tail,
                w,
            )
        };
        match layout.hug {
            Some(group) => w.indent_if_break(group, write),
            None => w.indent(write),
        }
    }
}
