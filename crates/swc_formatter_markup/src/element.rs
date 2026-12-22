//! Choose one body policy before coordinating the opening and closing tags.
use super::*;
use attributes::{Bracket, Content};

#[derive(Clone, Copy)]
enum Body {
    Empty,
    Children,
    Verbatim,
    Guest,
    Xml,
    HtmlPre { start: usize, defer: bool },
    PreserveText,
}

// Leave explicit CSS whitespace control to the renderer, including custom
// property values.
fn controls_whitespace(style: &str) -> bool {
    style
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .any(|key| {
            key.eq_ignore_ascii_case("white-space")
                || key.eq_ignore_ascii_case("white-space-collapse")
        })
}

fn preserve_svg_space(tag: Node<'_>, source: &str, inherited: bool) -> bool {
    let mut space = None;
    for (key, attr) in tag.named_attributes(source) {
        if key.eq_ignore_ascii_case("xml:space") {
            space = Some(attr.unquoted_value(source));
        } else if key.eq_ignore_ascii_case("white-space")
            || key.eq_ignore_ascii_case("style") && controls_whitespace(attr.unquoted_value(source))
        {
            return true;
        }
    }
    xml::preserve_space(space, inherited)
}

impl<'a> Formatter<'a, '_> {
    pub(super) fn preserve_body(
        &self,
        tag: Node<'_>,
        namespace: Namespace,
        inherited: bool,
    ) -> bool {
        if namespace == Namespace::Svg && preserve_svg_space(tag, self.source, inherited) {
            return true;
        }
        let name = tag.tag_name(self.source);
        if name == "title"
            && matches!(
                self.dialect(),
                Dialect::Astro | Dialect::Vue | Dialect::Svelte
            )
        {
            return true;
        }
        if ["pre", "textarea", "listing", "plaintext", "xmp"]
            .iter()
            .any(|n| name.eq_ignore_ascii_case(n))
        {
            return true;
        }
        let opt_out = match self.dialect() {
            Dialect::Vue => "v-pre",
            Dialect::Astro => "is:raw",
            _ => return false,
        };
        tag.attribute(self.source, opt_out).is_some()
    }

    fn body_mode(
        &self,
        tag: Node<'_>,
        namespace: Namespace,
        body: &[syntax::Entry],
        contents: &str,
        stop: usize,
        position: Position<'_>,
    ) -> Body {
        let name = tag.tag_name(self.source);
        if self.dialect() == Dialect::Svelte {
            if (namespace != Namespace::Svg && position.preformatted)
                || matches!(name, "pre" | "textarea")
            {
                return Body::PreserveText;
            }
            if name == "template"
                && (tag.attribute(self.source, "lang") == Some("pug")
                    || tag.attribute(self.source, "type") == Some("text/pug"))
            {
                return Body::Verbatim;
            }
        }
        if body.is_empty() {
            return Body::Empty;
        }
        if self.dialect() == Dialect::Xml {
            return Body::Xml;
        }
        if self.preserve_body(tag, namespace, position.preformatted) {
            if namespace == Namespace::Svg || name == "title" {
                return Body::PreserveText;
            }
            if self.html_layout()
                && matches!(name, "textarea" | "pre" | "listing")
                && siblings(body).all(|n| {
                    matches!(
                        n.kind,
                        T(K::Text | K::Rcdata | K::Entity) | R(S::Interpolation)
                    )
                })
            {
                // HTML discards one initial newline. Other whitespace is data.
                let value = contents
                    .strip_prefix("\r\n")
                    .or_else(|| contents.strip_prefix(['\r', '\n']))
                    .unwrap_or(contents);
                let start = stop - value.len();
                let defer = siblings(body)
                    .find(|n| n.span.end as usize > start)
                    .is_some_and(|n| n.kind == R(S::Interpolation));
                return Body::HtmlPre { start, defer };
            }
            return Body::Verbatim;
        }
        if matches!(body,[entry] if entry.kind==T(K::RawText)) {
            Body::Guest
        } else if self.preserve_whitespace {
            Body::PreserveText
        } else {
            Body::Children
        }
    }

    // A newline emitted between tags or raw runs would become part of
    // the value. Only the delimiters and interpolations can break.
    pub(super) fn preformatted_children(
        &self,
        body: &[syntax::Entry],
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        for node in siblings(body) {
            match node.kind {
                R(S::Element(_)) if !node.damaged => self.element(
                    node,
                    Position {
                        preformatted: true,
                        ..Default::default()
                    },
                    w,
                )?,
                R(S::Interpolation) if !node.damaged => self.interpolation(node, w)?,
                R(S::Block(_)) if self.preserve_whitespace && !node.damaged => {
                    w.group(false, |w| self.control(node, false, w))?
                }
                _ => w.literal_text(node.text(self.source)),
            }
        }
        Ok(())
    }

    fn html_preformatted(
        &self,
        body: &[syntax::Entry],
        mut cursor: usize,
        stop: usize,
        defer: bool,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        if cursor == stop {
            return Ok(());
        }
        if !defer {
            w.dedent_to_root(|w| w.soft_line());
        }
        w.indent(|w| {
            if defer {
                w.soft_line();
                w.text(">");
            }
            for n in siblings(body).filter(|n| n.kind == R(S::Interpolation)) {
                w.literal_text(&self.source[cursor..n.span.start as usize]);
                self.interpolation(n, w)?;
                cursor = n.span.end as usize;
            }
            w.literal_text(&self.source[cursor..stop]);
            Ok(())
        })
    }

    pub(super) fn element(
        &self,
        node: Node<'_>,
        position: Position<'_>,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let Position {
            top,
            comment,
            marker,
            ..
        } = position;
        let ignore_attributes = comment
            .and_then(|s| s.strip_prefix("prettier-ignore-attribute"))
            .filter(|s| s.is_empty() || s.starts_with(space));
        let Some((tag, rest)) = split(node.children) else {
            return Ok(());
        };
        let end = siblings(rest).last().filter(|n| n.kind == R(S::EndTag));
        // A recovered end tag can contain source that a reconstructed
        // closing tag would discard. Keep its element intact.
        if end.is_some_and(|tag| tag.children.iter().any(|child| child.damaged)) {
            w.literal_text(node.text(self.source));
            return Ok(());
        }
        let body = &rest[..rest.len() - end.map_or(0, |e| e.children.len() + 1)];
        let start = tag.span.end as usize;
        let stop = end.map_or(node.span.end, |e| e.span.start) as usize;
        let contents = &self.source[start..stop];
        let R(S::Element(namespace)) = node.kind else {
            unreachable!()
        };
        let empty = contents.trim_ascii().is_empty();
        let collapse = end.is_some()
            && match self.dialect() {
                Dialect::Xml => contents.is_empty(),
                Dialect::Astro => {
                    empty
                        && (contents.is_empty() || contents.contains(['\r', '\n']))
                        && self.astro_self_closing(tag)
                        && !self.preserve_body(tag, namespace, position.preformatted)
                }
                _ => false,
            };
        let html = self.html_document && namespace == Namespace::Html;
        let name = self.element_name(tag.tag_name(self.source), html);
        let mode = self.body_mode(tag, namespace, body, contents, stop, position);
        let layout = match mode {
            Body::Children => self.content_layout((namespace, name), body, contents, position, w),
            Body::PreserveText if self.dialect() == Dialect::Svelte => {
                self.svelte_preformatted_layout(name, body, contents, position)
            }
            _ => children::Layout::default(),
        };
        let bracket = match mode {
            Body::HtmlPre { defer: true, .. } => Bracket::Deferred,
            _ if layout.leading == children::Edge::Tag => Bracket::Deferred,
            Body::PreserveText if self.dialect() == Dialect::Svelte => Bracket::Preserve,
            _ => Bracket::Own,
        };
        let shape = if collapse {
            Content::Collapsed
        } else if layout.dangling {
            Content::Whitespace
        } else if !empty {
            Content::Filled
        } else if self.dialect() == Dialect::Svelte
            && contents.is_empty()
            && end.is_some()
            && !self.block_child(node, position)
        {
            Content::Tight
        } else {
            Content::Empty
        };
        let opening = attributes::Opening {
            name,
            html,
            bracket,
            marker,
            shape,
            group: layout.hug,
            vue_block: top && self.dialect() == Dialect::Vue && !self.html_document,
        };
        let closing_name = match end {
            Some(end) => Some(if html {
                name
            } else {
                end.tag_name(self.source)
            }),
            // Only materialize a boundary closed by the next start tag.
            // Ending at EOF or unwinding for an ancestor can mean recovery.
            None if self.html_layout()
                && node.implicitly_closed_before_sibling(tag, self.source) =>
            {
                Some(name)
            }
            None => None,
        };
        let expand = layout.force
            || self.dialect() == Dialect::Astro
                && !empty
                && siblings(tag.children)
                    .filter(|n| matches!(n.kind, R(S::Attribute | S::Directive)))
                    .nth(1)
                    .is_some();
        let write = |w: &mut Writer<'a>| {
            self.start_tag(tag, ignore_attributes, opening, w)?;
            if collapse {
                return Ok(());
            }
            // For an inline Svelte element the final bracket can break
            // independently when the text that follows would overflow.
            let hugged = (self.dialect() == Dialect::Svelte
                && closing_name.is_some()
                && layout.leading == children::Edge::Tag
                && layout.trailing == children::Edge::Tag)
                .then(|| w.begin_group(false.into(), None));
            match mode {
                Body::Empty => {}
                Body::Children => self.element_children(body, layout, closing_name, w)?,
                Body::Verbatim => w.literal_text(contents),
                Body::Guest => self.raw_body(tag, contents, top, w)?,
                Body::Xml => self.xml_children(tag, body, contents, position.preformatted, w)?,
                Body::HtmlPre { start, defer } => {
                    self.html_preformatted(body, start, stop, defer, w)?
                }
                Body::PreserveText => w.indent(|w| {
                    if layout.leading == children::Edge::Tag {
                        layout.leading.write(layout.hug, w);
                        w.text(">");
                    }
                    self.preformatted_children(body, w)
                })?,
            }
            if let Some(closing_name) = closing_name {
                if let Some(marker) = layout.child_marker {
                    w.soft_line();
                    w.text(marker);
                } else if layout.trailing != children::Edge::Tag {
                    layout.trailing.write(layout.hug, w);
                }
                if !layout.close_in_text {
                    // Keep a script closer in one text instruction so the
                    // enclosing JavaScript template can escape it atomically.
                    if html && closing_name == "script" {
                        w.text("</script");
                    } else {
                        w.text("</");
                        w.text(closing_name);
                    }
                }
                if let Some(group) = hugged {
                    w.end_group(group);
                }
                if marker != EndMarker::Deferred {
                    if layout.trailing == children::Edge::Tag && layout.child_marker.is_none() {
                        layout.trailing.write(layout.hug, w);
                    }
                    w.text(">");
                }
            }
            Ok(())
        };
        if layout.dangling && bracket == Bracket::Deferred {
            write(w)
        } else {
            w.group(expand, write)
        }
    }
}
