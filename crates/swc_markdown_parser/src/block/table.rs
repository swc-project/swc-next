use smallvec::SmallVec;

use super::{DelimitedBlocks, Parser, can_continue_row, complete_html_tag, trim, visible};
use crate::{
    Alignment, BlockEvent, SourceLine, Span, Syntax, Table, TableCell, source::span_bytes,
};

impl Parser<'_> {
    pub(super) fn table(
        &self,
        lines: &[SourceLine],
        start: usize,
        header: Header,
        delimited: &mut DelimitedBlocks,
    ) -> (usize, BlockEvent) {
        let source = self.source;
        let syntax = &self.options.syntax;
        let columns = header.cells.len();
        let mut cell_capacity = columns;
        let mut end = 2;
        for &line in &lines[2..] {
            if !is_body_row(source, line, syntax, |visible| {
                delimited
                    .open(
                        source,
                        visible,
                        start + end,
                        lines[end + 1..].iter().copied(),
                        syntax,
                    )
                    .is_some()
            }) {
                break;
            }
            // A wide header may be followed by many short rows.
            cell_capacity += columns.min(line.content_len());
            end += 1;
        }

        let mut cells = Vec::with_capacity(cell_capacity);
        let mut row_ends = Vec::with_capacity(end - 1);
        cells.extend(
            header
                .cells
                .into_iter()
                .zip(header.alignments)
                .map(|(span, alignment)| TableCell { span, alignment }),
        );
        row_ends.push(cells.len() as u32);
        for &line in &lines[2..end] {
            for_each_cell(source, line.content, |span| {
                cells.push(TableCell {
                    alignment: Alignment::None,
                    span,
                });
            });
            row_ends.push(cells.len() as u32);
        }
        (
            end,
            BlockEvent::Table(Table {
                cells: cells.into_boxed_slice(),
                row_ends: row_ends.into_boxed_slice(),
            }),
        )
    }
}

type CellSpans = SmallVec<[Span; 4]>;
pub(super) struct Header {
    cells: CellSpans,
    alignments: SmallVec<[Alignment; 4]>,
}

// GFM splits the row before interpreting inline escapes. As in cmark-gfm,
// a backslash directly before a pipe keeps it in the cell, even after another
// backslash. Syntax markers must use the same boundaries as the cell parser.
pub(crate) fn table_pipes(bytes: &[u8]) -> impl Iterator<Item = usize> + '_ {
    memchr::memchr_iter(b'|', bytes).filter(|&i| i == 0 || bytes[i - 1] != b'\\')
}

fn for_each_cell(source: &str, span: Span, mut push: impl FnMut(Span)) {
    let span = trim(source, span);
    let bytes = span_bytes(source, span);
    let mut begin = span.start;
    for offset in table_pipes(bytes) {
        let pipe = span.start + offset as u32;
        if offset != 0 {
            push(trim(source, begin..pipe));
        }
        begin = pipe + 1;
    }
    if begin < span.end {
        push(trim(source, begin..span.end));
    }
}

fn table_alignments(delimiter: &str) -> impl Iterator<Item = Option<Alignment>> {
    let cells = delimiter.trim_matches([' ', '\t']);
    let cells = cells.strip_prefix('|').unwrap_or(cells);
    let cells = cells.strip_suffix('|').unwrap_or(cells);
    cells.split('|').map(|cell| {
        let cell = cell.trim_matches([' ', '\t']);
        let dashes = cell.strip_prefix(':').unwrap_or(cell);
        let dashes = dashes.strip_suffix(':').unwrap_or(dashes);
        if dashes.is_empty() || !dashes.bytes().all(|b| b == b'-') {
            return None;
        }
        Some(match (cell.starts_with(':'), cell.ends_with(':')) {
            (true, true) => Alignment::Center,
            (true, false) => Alignment::Left,
            (false, true) => Alignment::Right,
            (false, false) => Alignment::None,
        })
    })
}

/// Whether a line has the cell structure of a GFM table delimiter row.
/// A single column without pipes needs an alignment colon to distinguish it from Setext.
pub fn is_table_delimiter_row(line: &str) -> bool {
    table_alignments(line).all(|cell| cell.is_some())
}

pub(super) fn is_delimiter_start(first: Option<u8>) -> bool {
    matches!(first, Some(b'-' | b':' | b'|'))
}

pub(super) fn header(
    source: &str,
    header: SourceLine,
    delimiter: SourceLine,
    syntax: &Syntax,
) -> Option<Header> {
    let delimiter = visible(source, delimiter, syntax.dialect)?.content_text(source);
    // Bare dashes can underline a Setext heading even when its text contains pipes.
    if !delimiter.contains(['|', ':']) {
        return None;
    }
    let header = visible(source, header, syntax.dialect)?.content;
    let alignments: SmallVec<[Alignment; 4]> =
        table_alignments(delimiter).collect::<Option<_>>()?;
    let mut cells = CellSpans::new();
    for_each_cell(source, header, |span| cells.push(span));
    (!cells.is_empty() && cells.len() == alignments.len()).then_some(Header { cells, alignments })
}

pub(super) fn is_body_row(
    source: &str,
    line: SourceLine,
    syntax: &Syntax,
    opens_block: impl FnOnce(SourceLine) -> bool,
) -> bool {
    if line.lazy {
        return false;
    }
    let Some(line) = visible(source, line, syntax.dialect) else {
        return false;
    };
    // A leading pipe cannot open an interrupting block.
    if let Some(tail) = line.content_text(source).strip_prefix('|') {
        // Even an empty cell needs two boundaries.
        return !tail.trim_end_matches([' ', '\t']).is_empty();
    }
    can_continue_row(source, line, syntax, opens_block) && !complete_html_tag(source, line)
}
