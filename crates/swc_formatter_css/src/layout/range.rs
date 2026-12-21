//! Select while the parser's current top-level item is still available.
//! Only descend when both endpoints are inside the same style block.

use std::range::Range;

use swc_next_formatter_core::Writer;
use swc_next_formatter_host::{FormatContext, RangeDocument, RangeDocumentProducer, selected_text};

use super::{
    At, CSS_SPACE, Context, Formatter, Items, K, Node, Region, S, Token, control_directive, inside,
    module_selector, siblings, syntax,
};
use crate::{
    CssDocumentProducer, Dialect, Error, FormatRangeError, SyntaxOptions, front_matter::FrontMatter,
};

impl RangeDocumentProducer for CssDocumentProducer {
    type RangeError = FormatRangeError;

    fn produce_range<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        requested: Range<u32>,
        options: &SyntaxOptions,
    ) -> Result<Option<RangeDocument<'a>>, FormatRangeError> {
        let selected = selected_text::<Error>(source, requested)?;
        if selected.is_empty() {
            return Ok(None);
        }
        let content = source.strip_prefix('\u{feff}').unwrap_or(source);
        let header = FrontMatter::parse(content);
        let body = header.map_or(content, |header| header.rest);
        let mut writer = Writer::new(context.allocator());
        if requested.start == 0 && requested.end as usize == source.len() {
            if source.len() != content.len() {
                writer.text("\u{feff}");
            }
            if let Some(header) = header {
                header.write(&mut writer, context)?;
            }
            crate::write_body(&mut writer, context.print_options(), source, body, *options)?;
            return Ok(Some(RangeDocument::new(requested, "", "", writer.finish())));
        }

        let offset = (source.len() - body.len()) as u32;
        let start = requested.start.max(offset);
        if start >= requested.end {
            return Ok(None);
        }
        let text = &source[start as usize..requested.end as usize];
        let trimmed = text.trim_matches(CSS_SPACE);
        if trimmed.is_empty() {
            return Ok(None);
        }
        let start = start - offset + (text.len() - text.trim_start_matches(CSS_SPACE).len()) as u32;
        let range = (start..start + trimmed.len() as u32).into();
        let layout = context.print_options();
        let selection = match options.dialect {
            Dialect::Css | Dialect::PostCss => {
                Formatter::<false>::new(body, *options, layout).selection(&mut writer, range)
            }
            Dialect::Scss | Dialect::Less => {
                Formatter::<true>::new(body, *options, layout).selection(&mut writer, range)
            }
        }
        .map_err(|mut error| {
            error.span.start += offset;
            error.span.end += offset;
            error
        })?;
        let Some(bounds) = selection.bounds(body) else {
            return Ok(None);
        };
        let start = offset + bounds.start;
        let end = offset + bounds.end;
        if start == 0 && end as usize == source.len() {
            selection.items.finish_document(&mut writer, source);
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
            writer.finish(),
        )))
    }
}

#[derive(Default)]
struct Selection {
    start: Option<u32>,
    items: Items,
}

impl Selection {
    fn bounds(&self, source: &str) -> Option<Range<u32>> {
        let start = self.start?;
        let mut end = self.items.end?;
        // A final unterminated declaration may span whitespace up to the
        // closing brace. Keep that whitespace outside an ordinary edit.
        if !self.items.owns_closing_gap {
            let text = &source[start as usize..end as usize];
            end -= (text.len() - text.trim_end_matches(CSS_SPACE).len()) as u32;
        }
        Some((start..end).into())
    }
}

impl<'a, const EXTENDED: bool> Formatter<'a, EXTENDED> {
    fn selection(&self, w: &mut Writer<'a>, requested: Range<u32>) -> Result<Selection, Error> {
        let mut selection = Selection::default();
        syntax::parse(
            self.source,
            self.options.dialect,
            syntax::Root::Stylesheet,
            |node| {
                self.select(w, &mut selection, node, requested);
            },
        )?;
        Ok(selection)
    }

    fn select(
        &self,
        w: &mut Writer<'a>,
        selection: &mut Selection,
        node: Node<'_>,
        requested: Range<u32>,
    ) {
        if node.span.start >= requested.end || node.kind == Token(K::Semicolon) {
            return;
        }
        if selection.start.is_some() {
            self.item(w, &mut selection.items, node);
            return;
        }
        // An ignore directive may precede the selection. A protected
        // subtree can never be the first item of a replacement.
        if matches!(node.kind, Token(K::Comment | K::LineComment)) {
            selection.items.ignore |= self.ignore_comment(node);
            return;
        }
        if std::mem::take(&mut selection.items.ignore) || node.span.end <= requested.start {
            return;
        }
        if node.span.start < requested.start
            && requested.end < node.span.end
            && let Some(block) = siblings(node.children).find(|n| n.kind == Region(S::Block))
            && block.span.start < requested.start
            && requested.end < block.span.end
        {
            let mut nested = self.nested();
            match node.kind {
                Region(S::QualifiedRule) if module_selector(self.text(node.span)) => {
                    nested.properties = super::Properties::Module;
                }
                Region(S::AtRule(at)) => {
                    nested.context = match at {
                        At::Keyframes => Context::Keyframes,
                        At::Scss
                            if siblings(node.children)
                                .next()
                                .is_some_and(|n| control_directive(self.text(n.span))) =>
                        {
                            Context::Control
                        }
                        _ => Context::AtRule,
                    };
                }
                _ => {}
            }
            for child in siblings(inside(block)) {
                nested.select(w, selection, child, requested);
            }
            return;
        }
        selection.start = Some(node.span.start);
        self.item(w, &mut selection.items, node);
    }
}
