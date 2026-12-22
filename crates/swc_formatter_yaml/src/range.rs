use std::range::Range;

use swc_next_formatter_core::Writer;
use swc_next_formatter_host::{
    FormatContext, FormatEdit, FormatSession, RangeDocument, RangeDocumentProducer, selected_text,
};
use swc_next_yaml_parser::{CollectionKind, CollectionStyle, EventKind as Kind, Span, span_text};

use crate::{
    Error, FormatOptions, Formatter, Node, SyntaxOptions, YamlDocumentProducer, has_pragma,
    mapping::PairContext,
};

/// Invalid UTF-8 selection or a YAML formatting failure.
pub type FormatRangeError = swc_next_formatter_host::FormatRangeError<Error>;

/// Format complete mapping pairs or sequence items covering a half-open UTF-8
/// byte selection. Flow collections and multiline scalars stay with their entry.
/// Empty, ignored and unchanged selections yield no edit. Selecting the whole
/// stream also applies pragma insertion and the final line ending as in [crate::format].
pub fn format_range(
    source: &str,
    requested: impl Into<Span>,
    options: FormatOptions,
) -> Result<Option<FormatEdit>, FormatRangeError> {
    let requested = requested.into();
    let text = selected_text::<Error>(source, requested)?;
    if text.is_empty() || options.require_pragma && !has_pragma(source) {
        return Ok(None);
    }
    let (source_range, replacement) = if text.len() == source.len() {
        (requested, crate::format(source, options)?)
    } else {
        let session = FormatSession::new(options.layout);
        let Some(doc) =
            session.produce_range(&YamlDocumentProducer, source, requested, &options.syntax)?
        else {
            return Ok(None);
        };
        (doc.source_range(), doc.print(options.layout))
    };
    Ok(
        (span_text(source, source_range) != replacement).then_some(FormatEdit {
            source_range,
            replacement,
        }),
    )
}

impl RangeDocumentProducer for YamlDocumentProducer {
    type RangeError = FormatRangeError;

    fn produce_range<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        requested: Span,
        options: &SyntaxOptions,
    ) -> Result<Option<RangeDocument<'a>>, FormatRangeError> {
        let text = selected_text::<Error>(source, requested)?;
        if text.is_empty() {
            return Ok(None);
        }
        if text.len() == source.len() {
            let mut doc = self.write(context, source, *options)?.finish();
            if source.starts_with('\u{feff}') {
                let mut writer = Writer::new(context.allocator());
                writer.text("\u{feff}");
                writer.write_doc(&doc);
                doc = writer.finish();
            }
            return Ok(Some(RangeDocument::new(requested, "", "", doc)));
        }

        let content = text.trim_ascii_start();
        if content.is_empty() {
            return Ok(None);
        }
        let start = requested.end - content.len() as u32;
        let end = start + content.trim_ascii_end().len() as u32;
        let formatter = Formatter::new(context, source, *options)?;
        Ok(formatter.range(context, Span { start, end })?)
    }
}

#[derive(Clone, Copy)]
struct Block<'n> {
    node: &'n Node,
    kind: CollectionKind,
    context: PairContext,
}

impl<'a> Formatter<'a> {
    fn range(
        &self,
        context: FormatContext<'a, '_>,
        requested: Span,
    ) -> Result<Option<RangeDocument<'a>>, Error> {
        let mut nodes = self.tree.roots.as_slice();
        let mut block = None;
        let entries = loop {
            let Some(entries) = self.selected_entries(nodes, block, requested) else {
                return Ok(None);
            };
            let selected = &nodes[entries];
            // A selection touching a key or '-' includes its complete value.
            // Comments and markers outside the selected roots do not count.
            let Some(index) = selected.iter().position(|node| {
                node.content()
                    && (selected.len() == 1
                        || node.span.start <= requested.start && requested.end <= node.span.end)
            }) else {
                break entries;
            };
            let node = &selected[index];
            let mut properties = selected[..index]
                .iter()
                .rev()
                .take_while(|n| n.property() || n.kind == Kind::Comment);
            let comment = properties.clone().find(|n| n.kind == Kind::Comment);
            if comment.is_some_and(|n| self.ignore(n)) || self.ignored_in_flow(node, requested) {
                return Ok(None);
            }
            let Kind::CollectionStart {
                kind,
                style: CollectionStyle::Block,
            } = node.kind
            else {
                break entries;
            };
            let root = block.is_none();
            let set = properties.any(|n| self.set_tag(n));
            block = Some(Block {
                node,
                kind,
                context: PairContext::Block { root, set },
            });
            nodes = self.tree.children(node);
        };

        let selected = &nodes[entries];
        let first = &selected[0];
        let last = selected.last().unwrap();
        let line = span_text(self.source, first.line_start()..first.span.start);
        // Document markers between roots must stay at column zero.
        let (start, prefix) = if block.is_none() && line.trim_ascii().is_empty() {
            (first.line_start(), "")
        } else {
            (first.span.start, line)
        };
        let indent = &prefix[..prefix.len() - prefix.trim_start_matches([' ', '\t']).len()];
        let mut w = Writer::new(context.allocator());
        if let Some(block) = block {
            // The host supplies leading spaces. In a compact block such as
            // "- key: value", also align under the key after "- ".
            w.align(prefix.len() - indent.len(), |w| {
                self.block(w, block.node, block.kind, block.context, entries)
            })?;
        } else {
            self.stream(&mut w, selected, false)?;
        }
        let mut end = last.span.end;
        if !self.preserve_spaces(last) {
            w.trim();
            // An unterminated blank line can be the last line of a kept
            // scalar. Leave its indentation in the suffix so it still exists.
            if end as usize == self.source.len() && self.tree.ends_in_block(last) {
                end = self.source.trim_end_matches([' ', '\t']).len() as u32;
            }
        }
        Ok(Some(RangeDocument::new(
            start..end,
            prefix,
            indent,
            w.finish(),
        )))
    }

    // Flow punctuation and wrapping belong to the containing entry, but a
    // selection wholly inside a verbatim child must not reflow that entry.
    fn ignored_in_flow(&self, node: &Node, requested: Span) -> bool {
        if !matches!(
            node.kind,
            Kind::CollectionStart {
                style: CollectionStyle::Flow,
                ..
            }
        ) {
            return false;
        }
        let nodes = self.tree.children(node);
        let mut ignored = false;
        for (i, child) in nodes.iter().enumerate() {
            if child.span.start >= requested.end {
                break;
            }
            match child.kind {
                Kind::Comment => ignored = self.flow_ignore(nodes, i),
                Kind::FlowEntry => ignored = false,
                _ if child.span.end <= requested.start => continue,
                _ if ignored => {
                    return nodes[i..]
                        .iter()
                        .take_while(|n| n.kind != Kind::FlowEntry)
                        .any(|n| requested.end <= n.span.end);
                }
                _ => return self.ignored_in_flow(child, requested),
            }
        }
        false
    }

    // Leave comments and ignored entries outside the two endpoints alone.
    // Those between the endpoints are handled by the regular layout walk.
    fn selected_entries(
        &self,
        nodes: &[Node],
        block: Option<Block<'_>>,
        requested: Span,
    ) -> Option<Range<usize>> {
        let mut selected = None;
        let mut ignored = false;
        let mut i = 0;
        while let Some(node) = nodes.get(i) {
            if node.span.start >= requested.end {
                break;
            }
            let start = i;
            if node.kind == Kind::Comment {
                if i == 0 || !self.same_line(&nodes[i - 1], node) {
                    ignored = self.ignore(node);
                }
                i += 1;
                continue;
            }
            if matches!(
                node.kind,
                Kind::DocumentStart | Kind::DocumentEnd | Kind::Directive
            ) {
                i += 1;
                continue;
            }
            i = match block {
                Some(block) => self.block_entry_end(block.node, block.kind, start),
                None => self.stream_item_end(nodes, start),
            };
            if !ignored && nodes[i - 1].span.end > requested.start {
                selected.get_or_insert(Range { start, end: i }).end = i;
            }
            ignored = false;
        }
        selected
    }
}
