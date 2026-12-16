use std::{error::Error, fmt, ops::Range};

use swc_next_formatter_core::Writer;
use swc_next_formatter_host::{EmbeddedError, FormatContext, RangeDocument, RangeDocumentProducer};
use swc_next_markdown_parser::{Block, BlockExtension, BlockKind, Document, Ignore, Span, parse};

use crate::{DeferredBlock, EmbeddedBlock, Formatter, MarkdownDocumentProducer, SyntaxOptions};

/// An invalid Markdown selection or a failure formatting one of its embedded blocks.
#[derive(Debug)]
pub enum FormatRangeError {
    InvalidRange {
        requested: Range<usize>,
        source_len: usize,
    },
    Format(EmbeddedError),
}

impl fmt::Display for FormatRangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRange {
                requested,
                source_len,
            } => write!(
                f,
                "invalid UTF-8 byte range {requested:?} for source of length {source_len}"
            ),
            Self::Format(error) => error.fmt(f),
        }
    }
}

impl Error for FormatRangeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidRange { .. } => None,
            Self::Format(error) => Some(error),
        }
    }
}

impl From<EmbeddedError> for FormatRangeError {
    fn from(error: EmbeddedError) -> Self {
        Self::Format(error)
    }
}

impl RangeDocumentProducer for MarkdownDocumentProducer {
    type RangeError = FormatRangeError;

    fn produce_range<'a>(
        &self,
        context: FormatContext<'a, '_>,
        source: &'a str,
        requested: Range<usize>,
        options: &SyntaxOptions,
    ) -> Result<Option<RangeDocument<'a>>, FormatRangeError> {
        let Some(selected) = selection(source, requested)? else {
            return Ok(None);
        };
        Formatter::new(&parse(source), context, *options, None)
            .range(selected)
            .map_err(Into::into)
    }
}

/// Format complete top-level blocks intersecting one UTF-8 byte range of a parsed document.
pub fn ast_range_to_doc<'a>(
    document: &Document<'a>,
    requested: Range<usize>,
    context: FormatContext<'a, '_>,
    options: SyntaxOptions,
) -> Result<Option<RangeDocument<'a>>, FormatRangeError> {
    let Some(selected) = selection(document.source(), requested)? else {
        return Ok(None);
    };
    Formatter::new(document, context, options, None)
        .range(selected)
        .map_err(Into::into)
}

/// Produce a range Doc and the selected embedded blocks in label order for an external printer.
pub fn plugin_range_document<'a>(
    document: &Document<'a>,
    requested: Range<usize>,
    context: FormatContext<'a, '_>,
    options: SyntaxOptions,
) -> Result<Option<(RangeDocument<'a>, Vec<EmbeddedBlock>)>, FormatRangeError> {
    let selected = deferred_range_document(document, requested, context, options)?;
    Ok(selected.map(|(doc, slots)| (doc, slots.into_iter().map(|slot| slot.block).collect())))
}

/// Collect the selected fallback document and requests in label order.
pub fn deferred_range_document<'a>(
    document: &Document<'a>,
    requested: Range<usize>,
    context: FormatContext<'a, '_>,
    options: SyntaxOptions,
) -> Result<Option<(RangeDocument<'a>, Vec<DeferredBlock<'a>>)>, FormatRangeError> {
    let Some(selected) = selection(document.source(), requested)? else {
        return Ok(None);
    };
    let mut slots = Vec::new();
    let range = Formatter::new(document, context, options, Some(&mut slots)).range(selected)?;
    Ok(range.map(|doc| (doc, slots)))
}

const MARKDOWN_WHITESPACE: [char; 4] = [' ', '\t', '\n', '\r'];

fn selection(
    source: &str,
    requested: Range<usize>,
) -> Result<Option<Range<usize>>, FormatRangeError> {
    let text = source
        .get(requested.clone())
        .filter(|_| source.len() <= u32::MAX as usize)
        .ok_or_else(|| FormatRangeError::InvalidRange {
            requested: requested.clone(),
            source_len: source.len(),
        })?;
    if text.is_empty() {
        return Ok(None);
    }
    if requested == (0..source.len()) {
        return Ok(Some(requested));
    }
    let content = text.trim_matches(MARKDOWN_WHITESPACE);
    if content.is_empty() {
        return Ok(None);
    }
    let start = requested.start + text.len() - text.trim_start_matches(MARKDOWN_WHITESPACE).len();
    Ok(Some(start..start + content.len()))
}

impl<'a> Formatter<'a, '_, '_> {
    fn range(
        &mut self,
        requested: Range<usize>,
    ) -> Result<Option<RangeDocument<'a>>, EmbeddedError> {
        let source = self.document.source();
        if requested == (0..source.len()) {
            let mut doc = self.document()?;
            if source.starts_with('\u{feff}') {
                let mut writer = Writer::new(self.context.allocator());
                writer.text("\u{feff}");
                writer.write_doc(&doc);
                doc = writer.finish();
            }
            return Ok(Some(RangeDocument::new(requested, "", "", doc)));
        }
        let blocks = &self.document.blocks;
        let requested = Span::from(requested.start as u32..requested.end as u32);
        let Some(window) = selected_blocks(blocks, requested) else {
            return Ok(None);
        };
        let mut span =
            blocks[window.start].span().start as usize..blocks[window.end - 1].span().end as usize;
        let mut writer = Writer::new(self.context.allocator());
        self.block_window(blocks, window, &mut writer)?;
        // Both hosts splice the file's trailing whitespace back from the original source.
        let printable_end = source.trim_end_matches(MARKDOWN_WHITESPACE).len();
        if span.end > printable_end {
            span.end = printable_end;
            writer.trim();
        }
        Ok(Some(RangeDocument::new(span, "", "", writer.finish())))
    }
}

fn selected_blocks(blocks: &[Block], requested: Span) -> Option<Range<usize>> {
    let mut siblings = blocks
        .iter()
        .enumerate()
        .filter(|(_, b)| !matches!(b.kind, BlockKind::Blank))
        .peekable();
    let last_ignore_end = blocks
        .iter()
        .rposition(|b| matches!(b.kind, BlockKind::Ignore(Ignore::End)));
    let mut selected: Option<Range<usize>> = None;
    while let Some((first, block)) = siblings.next() {
        if block.span().start >= requested.end {
            break;
        }
        let mut last = first;
        match &block.kind {
            BlockKind::Ignore(Ignore::Next) => {
                siblings.next();
                continue;
            }
            BlockKind::Ignore(Ignore::Start) if last_ignore_end.is_some_and(|end| first < end) => {
                siblings.find(|(_, b)| matches!(b.kind, BlockKind::Ignore(Ignore::End)));
                continue;
            }
            BlockKind::Ignore(_) | BlockKind::Recovery(_) | BlockKind::Raw | BlockKind::Html => {
                continue;
            }
            BlockKind::List(list) => {
                // Adjacent lists choose alternating markers together. Normalizing just one
                // could join two lists even when their source contains a blank line.
                while let Some((index, _)) = siblings.next_if(|(_, b)| matches!(&b.kind, BlockKind::List(next) if list.ordered == next.ordered)) {
                    last = index;
                }
            }
            _ => {}
        }
        if requested.start < blocks[last].span().end
            && !blocks[first..=last].iter().any(|b| {
                b.span().start <= requested.start
                    && requested.end <= b.span().end
                    && ignored_in_children(b, requested)
            })
        {
            selected.get_or_insert(first..last + 1).end = last + 1;
        }
    }
    selected
}

fn ignored_in_children(block: &Block, requested: Span) -> bool {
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
