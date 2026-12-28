use std::range::Range;

use crate::document::{Block, BlockExtension, BlockKind, Builder, Document};
use swc_next_formatter_core::Writer;
use swc_next_formatter_host::{
    EmbeddedError, FormatContext, RangeDocument, RangeDocumentProducer, selected_text,
};
use swc_next_markdown_parser::{BlockEvent, Ignore, Span, parse_selected_with};

use crate::{DeferredBlock, EmbeddedBlock, Formatter, MarkdownDocumentProducer, SyntaxOptions};

/// An invalid Markdown selection or a failure formatting one of its embedded blocks.
pub type FormatRangeError = swc_next_formatter_host::FormatRangeError<EmbeddedError>;

impl RangeDocumentProducer for MarkdownDocumentProducer {
    type RangeError = FormatRangeError;

    fn produce_range<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        requested: Range<u32>,
        options: &SyntaxOptions,
    ) -> Result<Option<RangeDocument<'a>>, FormatRangeError> {
        source_range(source, requested, context, *options, None)
    }
}

/// Select a source range and collect its deferred embedded blocks in label order.
pub fn deferred_source_range<'a>(
    source: &'a str,
    requested: impl Into<Range<u32>>,
    context: FormatContext<'a, '_>,
    options: SyntaxOptions,
) -> Result<Option<(RangeDocument<'a>, Vec<DeferredBlock<'a>>)>, FormatRangeError> {
    let mut slots = Vec::new();
    let range = source_range(source, requested.into(), context, options, Some(&mut slots))?;
    Ok(range.map(|doc| (doc, slots)))
}

fn source_range<'a>(
    source: &'a str,
    requested: Range<u32>,
    context: FormatContext<'a, '_>,
    options: SyntaxOptions,
    slots: Option<&mut Vec<DeferredBlock<'a>>>,
) -> Result<Option<RangeDocument<'a>>, FormatRangeError> {
    let Some(requested) = selection(source, requested)? else {
        return Ok(None);
    };
    if requested.start == 0 && requested.end as usize == source.len() {
        return Formatter::new(&options.parse(source), context, options, slots)
            .range(requested)
            .map_err(Into::into);
    }
    let mut builder = Builder::default();
    let mut selected = None;
    let parse_options = options.parse_options();
    parse_selected_with(source, parse_options, &mut builder, |roots| {
        let blocks = roots.iter().map(|(span, event)| (span, Kind::event(event)));
        selected = selected_blocks(blocks, requested);
        selected.as_ref().map_or((0..0).into(), |w| w.context)
    });
    let Some(Window {
        blocks,
        context: scope,
        front_matter,
    }) = selected
    else {
        return Ok(None);
    };
    let window = (blocks.start - scope.start..blocks.end - scope.start).into();
    // Only the selected siblings and their layout neighbors were materialized.
    // Keep this view local to the edit. Public document APIs use the full tree.
    let view = builder.into_document(source, parse_options.syntax);
    Formatter::new(&view, context, options, slots)
        .selected_range(requested, window, front_matter)
        .map_err(Into::into)
}

/// Format complete top-level blocks intersecting one UTF-8 byte range of a parsed document.
pub fn ast_range_to_doc<'a>(
    document: &Document<'a>,
    requested: impl Into<Range<u32>>,
    context: FormatContext<'a, '_>,
    options: SyntaxOptions,
) -> Result<Option<RangeDocument<'a>>, FormatRangeError> {
    let Some(selected) = selection(document.source(), requested.into())? else {
        return Ok(None);
    };
    Formatter::new(document, context, options, None)
        .range(selected)
        .map_err(Into::into)
}

/// Produce a range Doc and the selected embedded blocks in label order for an external printer.
pub fn plugin_range_document<'a>(
    document: &Document<'a>,
    requested: impl Into<Range<u32>>,
    context: FormatContext<'a, '_>,
    options: SyntaxOptions,
) -> Result<Option<(RangeDocument<'a>, Vec<EmbeddedBlock>)>, FormatRangeError> {
    let selected = deferred_range_document(document, requested, context, options)?;
    Ok(selected.map(|(doc, slots)| (doc, slots.into_iter().map(|slot| slot.block).collect())))
}

/// Collect the selected fallback document and requests in label order.
pub fn deferred_range_document<'a>(
    document: &Document<'a>,
    requested: impl Into<Range<u32>>,
    context: FormatContext<'a, '_>,
    options: SyntaxOptions,
) -> Result<Option<(RangeDocument<'a>, Vec<DeferredBlock<'a>>)>, FormatRangeError> {
    let Some(selected) = selection(document.source(), requested.into())? else {
        return Ok(None);
    };
    let mut slots = Vec::new();
    let range = Formatter::new(document, context, options, Some(&mut slots)).range(selected)?;
    Ok(range.map(|doc| (doc, slots)))
}

const MARKDOWN_WHITESPACE: [char; 4] = [' ', '\t', '\n', '\r'];

fn selection(source: &str, requested: Range<u32>) -> Result<Option<Range<u32>>, FormatRangeError> {
    let text = selected_text(source, requested)?;
    if text.is_empty() {
        return Ok(None);
    }
    if text.len() == source.len() {
        return Ok(Some(requested));
    }
    let content = text.trim_start_matches(MARKDOWN_WHITESPACE);
    if content.is_empty() {
        return Ok(None);
    }
    let start = requested.end - content.len() as u32;
    let end = start + content.trim_end_matches(MARKDOWN_WHITESPACE).len() as u32;
    Ok(Some(Range { start, end }))
}

impl<'a> Formatter<'a, '_, '_> {
    fn range(&mut self, requested: Range<u32>) -> Result<Option<RangeDocument<'a>>, EmbeddedError> {
        let source = self.document.source();
        let allocator = self.context.allocator();
        if requested.start == 0 && requested.end == source.len() as u32 {
            let doc = self.document()?;
            return Ok(Some(RangeDocument::whole(allocator, source, doc)));
        }
        let blocks = self
            .document
            .blocks
            .iter()
            .map(|b| (b.span(), Kind::block(&b.kind)));
        let Some(window) = selected_blocks(blocks, requested) else {
            return Ok(None);
        };
        self.selected_range(requested, window.blocks, window.front_matter)
    }

    fn selected_range(
        &mut self,
        requested: Range<u32>,
        window: Range<usize>,
        front_matter: bool,
    ) -> Result<Option<RangeDocument<'a>>, EmbeddedError> {
        let blocks = &self.document.blocks;
        // A request wholly within an ignored descendant has only one owning
        // top-level block, including when its list has adjacent siblings.
        if blocks[window].iter().any(|block| {
            block.span().start <= requested.start
                && requested.end <= block.span().end
                && ignored_in_children(block, requested)
        }) {
            return Ok(None);
        }
        let source = self.document.source();
        let allocator = self.context.allocator();
        let mut span = Range {
            start: blocks[window.start].span().start,
            end: blocks[window.end - 1].span().end,
        };
        let mut writer = Writer::new(allocator);
        self.block_window(blocks, window, front_matter, &mut writer)?;
        // Both hosts splice the file's trailing whitespace back from the original source.
        let printable_end = source.trim_end_matches(MARKDOWN_WHITESPACE).len() as u32;
        if span.end > printable_end {
            span.end = printable_end;
            writer.trim();
        }
        Ok(Some(RangeDocument::new(span, "", "", writer.finish())))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Blank,
    Ignore(Ignore),
    List(bool),
    FrontMatter,
    Verbatim,
    Other,
}

impl Kind {
    fn event(event: &BlockEvent) -> Self {
        match event {
            BlockEvent::Blank => Self::Blank,
            BlockEvent::Ignore(ignore) => Self::Ignore(*ignore),
            BlockEvent::List { start, .. } => Self::List(start.is_some()),
            BlockEvent::FrontMatter(_) => Self::FrontMatter,
            BlockEvent::Recovery(_) | BlockEvent::Html => Self::Verbatim,
            _ => Self::Other,
        }
    }

    fn block(kind: &BlockKind) -> Self {
        match kind {
            BlockKind::Blank => Self::Blank,
            BlockKind::Ignore(ignore) => Self::Ignore(*ignore),
            BlockKind::List(list) => Self::List(list.ordered),
            BlockKind::FrontMatter(_) => Self::FrontMatter,
            BlockKind::Recovery(_) | BlockKind::Html => Self::Verbatim,
            _ => Self::Other,
        }
    }
}

struct Window {
    blocks: Range<usize>,
    context: Range<usize>,
    front_matter: bool,
}

// Both the parser's block plan and an existing AST use the same expansion.
// Include the previous nonblank sibling for the opening layout.
fn selected_blocks(
    blocks: impl Iterator<Item = (Span, Kind)> + Clone,
    requested: Range<u32>,
) -> Option<Window> {
    let mut siblings = blocks
        .enumerate()
        .filter_map(|(index, (span, kind))| (kind != Kind::Blank).then_some((index, span, kind)))
        .peekable();
    let front_matter = matches!(siblings.peek(), Some((0, _, Kind::FrontMatter)));
    let mut selected: Option<Window> = None;
    let mut previous = 0;
    let mut can_close_ignore = true;
    while let Some((first, span, kind)) = siblings.next() {
        if span.start >= requested.end {
            break;
        }
        let before = previous;
        previous = first;
        let mut end = span.end;
        match kind {
            Kind::Ignore(Ignore::Next) => {
                if let Some((target, ..)) = siblings.next() {
                    previous = target;
                }
                continue;
            }
            Kind::Ignore(Ignore::Start) if can_close_ignore => {
                let mut rest = siblings.clone();
                if let Some((last, ..)) = rest.find(|(_, _, k)| *k == Kind::Ignore(Ignore::End)) {
                    siblings = rest;
                    previous = last;
                } else {
                    // A subsequent opener cannot have a closer either.
                    can_close_ignore = false;
                }
                continue;
            }
            Kind::Ignore(_) | Kind::Verbatim => continue,
            Kind::List(_) => {
                // Adjacent lists choose alternating markers together even
                // when the source contains a blank line between them.
                while let Some((last, span, _)) = siblings.next_if(|(_, _, k)| *k == kind) {
                    previous = last;
                    end = span.end;
                }
            }
            _ => {}
        }
        if requested.start < end {
            let last = previous + 1;
            let window = selected.get_or_insert(Window {
                blocks: (first..last).into(),
                context: (before..last).into(),
                front_matter,
            });
            window.blocks.end = last;
            // List indentation looks past blank lines. A quote boundary
            // only depends on the immediate successor, even when blank.
            window.context.end = match siblings.peek() {
                Some((next, ..)) if matches!(kind, Kind::List(_)) => next + 1,
                Some(_) => last + 1,
                None => last,
            };
        }
    }
    selected
}

fn ignored_in_children(block: &Block, requested: Range<u32>) -> bool {
    let contains_ignore = |blocks: &[Block]| {
        let mut children = blocks
            .iter()
            .filter(|b| !matches!(b.kind, BlockKind::Blank));
        while let Some(child) = children.next() {
            // A selection can start on the enclosing quote or list prefix.
            let start = child
                .lines
                .first()
                .map_or(child.span().start, |line| line.raw.start);
            if start > requested.start {
                break;
            }
            if matches!(child.kind, BlockKind::Ignore(Ignore::Next)) {
                // Treat the directive, the intervening gap and its target as one span.
                let target = children.next().unwrap_or(child);
                if requested.end <= target.span().end {
                    return true;
                }
            } else if requested.end <= child.span().end {
                return matches!(child.kind, BlockKind::Ignore(_))
                    || ignored_in_children(child, requested);
            }
        }
        false
    };
    match &block.kind {
        BlockKind::BlockQuote(children)
        | BlockKind::Extension(
            BlockExtension::Alert {
                blocks: children, ..
            }
            | BlockExtension::Footnote {
                blocks: children, ..
            },
        ) => contains_ignore(children),
        // The item span starts at its marker, after any outer prefixes.
        // Let the child lines determine whether the selection starts inside.
        BlockKind::List(list) => list
            .items
            .iter()
            .find(|item| requested.end <= item.span.end)
            .is_some_and(|item| contains_ignore(&item.blocks)),
        BlockKind::Extension(BlockExtension::DescriptionList { entries }) => {
            entries.iter().any(|entry| {
                contains_ignore(&entry.terms)
                    || entry
                        .descriptions
                        .iter()
                        .any(|item| contains_ignore(&item.blocks))
            })
        }
        _ => false,
    }
}
