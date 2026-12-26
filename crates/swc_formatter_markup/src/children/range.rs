//! Resolve an edit on the same visible siblings that own the layout of a document.
use std::range::Range;

use swc_next_formatter_host::{RangeDocument, RangeDocumentProducer, selected_text};

use super::*;

impl RangeDocumentProducer for MarkupDocumentProducer {
    type RangeError = FormatRangeError;

    fn produce_range<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        requested: Range<u32>,
        options: &SyntaxOptions,
    ) -> Result<Option<RangeDocument<'a>>, FormatRangeError> {
        if selected_text::<EmbeddedError>(source, requested)?.is_empty() {
            return Ok(None);
        }
        let mut w = Writer::new(context.allocator());
        if requested.start == 0 && requested.end as usize == source.len() {
            let doc = self.write(context, source, *options)?.finish();
            let doc = if source.starts_with('\u{feff}') {
                w.text("\u{feff}");
                w.write_doc(&doc);
                w.finish()
            } else {
                doc
            };
            return Ok(Some(RangeDocument::new(requested, "", "", doc)));
        }

        let (mut f, _) = Formatter::from_source(context, source, *options, context.input_kind());
        let offset = (source.len() - f.source.len()) as u32;
        let start = requested.start.max(offset);
        if start >= requested.end {
            return Ok(None);
        }
        let text = &source[start as usize..requested.end as usize];
        let trimmed = text.trim_ascii();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let start = start - offset + (text.len() - text.trim_ascii_start().len()) as u32;
        let range = (start..start + trimmed.len() as u32).into();
        let fragment = context.input_kind() == InputKind::Fragment;
        let entries = syntax::parse(f.source, options.dialect, fragment);
        let Some(root) = f.prepare(&entries, context.input_kind()) else {
            return Ok(None);
        };
        let Some(bounds) = f.selection(root, range, &mut w)? else {
            return Ok(None);
        };
        let start = offset + bounds.start;
        let end = offset + bounds.end;
        if start == 0 && end as usize == source.len() && !fragment && !f.verbatim_tail(root) {
            w.hard_line();
        }
        let prefix = source[..start as usize]
            .rsplit(['\r', '\n'])
            .next()
            .unwrap();
        let line = prefix.trim_start_matches('\u{feff}');
        let indent = &line[..line.len() - line.trim_start_matches([' ', '\t']).len()];
        Ok(Some(RangeDocument::new(
            start..end,
            prefix,
            indent,
            w.finish(),
        )))
    }
}

enum Selection<'t> {
    Empty,
    Owner,
    Single(Child<'t>),
    Printed(Range<u32>),
}

impl<'a> Formatter<'a, '_> {
    fn selection(
        &self,
        root: Node<'_>,
        range: Range<u32>,
        w: &mut Writer<'a>,
    ) -> Result<Option<Range<u32>>, EmbeddedError> {
        use element::Body;

        let flow = match self.context.input_kind() {
            InputKind::Document => Flow::Root,
            InputKind::Fragment => Flow::Fragment,
        };
        let mut selected = self.select_run(root.children, flow, range, w)?;
        let mut owner = None;
        loop {
            let child = match selected {
                Selection::Empty => return Ok(None),
                Selection::Printed(bounds) => return Ok(Some(bounds)),
                Selection::Owner => break,
                Selection::Single(child) if child.verbatim => return Ok(None),
                Selection::Single(child) => child,
            };
            owner = Some(child);
            let node = child.node;
            selected = match node.kind {
                R(S::Element(namespace)) => {
                    let Some((tag, rest)) = split(node.children) else {
                        return Ok(None);
                    };
                    if range.start < tag.span.end {
                        break;
                    }
                    let Some(body) = self.element_body(node, tag, rest) else {
                        return Ok(None);
                    };
                    if body.end.is_some_and(|end| range.end > end.span.start) {
                        break;
                    }
                    let preformatted = child.position.preformatted;
                    match self.body_mode(tag, namespace, &body, preformatted) {
                        Body::Empty | Body::Verbatim => return Ok(None),
                        Body::Guest | Body::HtmlPre { .. } => break,
                        Body::Children => self.select_run(body.nodes, Flow::Element, range, w)?,
                        Body::Xml => match xml::content(tag, body.nodes, self.source, preformatted)
                        {
                            xml::Content::Text => return Ok(None),
                            xml::Content::Guest(_) => break,
                            xml::Content::Mixed { preserve } => self.select_preserved(
                                xml::elements(body.nodes, self.source),
                                preserve,
                                range,
                                w,
                            )?,
                        },
                        Body::PreserveText => self.select_preserved(
                            siblings(body.nodes).filter(|&n| self.editable_in_text(n)),
                            true,
                            range,
                            w,
                        )?,
                    }
                }
                R(S::Block(_)) => self.select_run(node.children, Flow::Control, range, w)?,
                _ => break,
            };
        }
        let Some(mut child) = owner else {
            return Ok(None);
        };
        child.verbatim |= self.preserve_whitespace && child.node.kind == T(K::Text);
        w.group(false, |w| self.child(child, Gap::None, w))?;
        Ok(Some(child.node.span))
    }

    // Only complete nodes are eligible in preserved content. Gaps, including
    // ignored elements and character data, remain contiguous source slices.
    fn select_preserved<'t>(
        &self,
        nodes: impl Iterator<Item = Node<'t>>,
        preformatted: bool,
        range: Range<u32>,
        w: &mut Writer<'a>,
    ) -> Result<Selection<'t>, EmbeddedError> {
        let mut selected = nodes
            .skip_while(|n| n.span.end <= range.start)
            .take_while(|n| n.span.start < range.end);
        let Some(first) = selected.next() else {
            return Ok(Selection::Empty);
        };
        let position = Position {
            preformatted,
            ..Default::default()
        };
        let Some(second) = selected.next() else {
            return Ok(Selection::Single(Child {
                node: first,
                position,
                block: false,
                verbatim: false,
            }));
        };
        let mut end = first.span.start;
        for node in [first, second].into_iter().chain(selected) {
            w.literal_text(span_text(self.source, end..node.span.start));
            self.preformatted_node(node, position, w)?;
            end = node.span.end;
        }
        Ok(Selection::Printed((first.span.start..end).into()))
    }

    fn select_run<'t>(
        &'t self,
        nodes: &'t [syntax::Entry],
        flow: Flow,
        range: Range<u32>,
        w: &mut Writer<'a>,
    ) -> Result<Selection<'t>, EmbeddedError> {
        let mut selected = self
            .visible(nodes, flow)
            .skip_while(|c| c.node.span.end <= range.start)
            .take_while(|c| c.node.span.start < range.end);
        let Some(first) = selected.next() else {
            return Ok(Selection::Empty);
        };
        let mut bounds = first.node.span;
        let selected = std::iter::once(first).chain(selected);
        for child in selected.clone() {
            if matches!(
                child.node.kind,
                R(S::BlockHeader | S::BlockEnd) | T(K::RawText | K::Rcdata)
            ) {
                return Ok(Selection::Owner);
            }
            bounds.end = child.node.span.end;
        }
        if bounds == first.node.span {
            return Ok(Selection::Single(first));
        }
        w.group(false, |w| {
            self.selected_siblings(selected, flow, bounds.start, w)
        })?;
        Ok(Selection::Printed(bounds))
    }

    fn selected_siblings<'t>(
        &self,
        children: impl Iterator<Item = Child<'t>>,
        flow: Flow,
        mut end: u32,
        w: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        if self.dialect() != Dialect::Xml && !self.preserve_whitespace {
            return self.write_children(children, flow, Tail::None, w);
        }
        // Gaps in mixed content are character data.
        for mut child in children {
            w.literal_text(span_text(self.source, end..child.node.span.start));
            child.verbatim |= child.node.kind == T(K::Text);
            self.child(child, Gap::None, w)?;
            end = child.node.span.end;
        }
        Ok(())
    }
}
