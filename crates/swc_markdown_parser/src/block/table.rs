use smallvec::SmallVec;

use super::{Parser, can_continue, complete_html_tag, list_marker, trim, visible};
use crate::{Alignment, BlockKind, SourceLine, Span, Table, TableCell, inline, source::span_bytes};

impl Parser<'_> {
    pub(super) fn table(&mut self, lines: &[SourceLine], header: Header) -> (usize, BlockKind) {
        let source = self.source;
        let columns = header.cells.len();
        let mut cell_capacity = columns;
        let mut end = 2;
        for &line in &lines[2..] {
            if !is_body_row(source, line) {
                break;
            }
            // A wide header may be followed by many short rows.
            cell_capacity += columns.min(line.content_len());
            end += 1;
        }

        let mut cells = Vec::with_capacity(cell_capacity);
        let mut row_ends = Vec::with_capacity(end - 1);
        let mut push_row = |line, spans: &[Span]| {
            cells.extend(
                spans
                    .iter()
                    .map(|&span| table_cell(source, line, span, self.inline_options())),
            );
            row_ends.push(cells.len() as u32);
        };
        let mut spans = header.cells;
        push_row(lines[0], &spans);
        for &line in &lines[2..end] {
            cell_spans(source, line.content, &mut spans);
            push_row(line, &spans);
        }
        for (cell, align) in cells.iter_mut().zip(header.alignments) {
            cell.alignment = align;
        }
        (
            end,
            BlockKind::Table(Table {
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

fn cell_spans(source: &str, span: Span, cells: &mut CellSpans) {
    cells.clear();
    let span = trim(source, span);
    let bytes = span_bytes(source, span);
    if bytes.is_empty() {
        return;
    }
    let mut begin = usize::from(bytes[0] == b'|');
    let mut p = begin;
    while let Some(offset) = memchr::memchr2(b'\\', b'|', &bytes[p..]) {
        p += offset;
        match bytes[p] {
            b'\\' if p + 1 < bytes.len() => {
                p += 2;
                continue;
            }
            b'|' => {
                cells.push(trim(
                    source,
                    span.start + begin as u32..span.start + p as u32,
                ));
                begin = p + 1;
            }
            _ => {}
        }
        p += 1;
    }
    if begin < bytes.len() || cells.is_empty() {
        cells.push(trim(source, span.start + begin as u32..span.end));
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

pub(super) fn header(source: &str, header: SourceLine, delimiter: SourceLine) -> Option<Header> {
    let delimiter = visible(source, delimiter)?.content_text(source);
    let header = visible(source, header)?.content;
    if !(delimiter.contains(['|', ':']) || span_bytes(source, header).contains(&b'|')) {
        return None;
    }
    let alignments: SmallVec<[Alignment; 4]> =
        table_alignments(delimiter).collect::<Option<_>>()?;
    let mut cells = CellSpans::new();
    cell_spans(source, header, &mut cells);
    (!cells.is_empty() && cells.len() == alignments.len()).then_some(Header { cells, alignments })
}

pub(super) fn is_body_row(source: &str, line: SourceLine) -> bool {
    !line.lazy
        && line.indent(source) < 4
        && can_continue(source, line)
        && list_marker(source, line).is_none()
        && !complete_html_tag(source, line)
}

fn table_cell(
    source: &str,
    mut line: SourceLine,
    span: Span,
    mut options: inline::Options<'_>,
) -> TableCell {
    line.content = span;
    line.virtual_spaces = 0;
    options.table_cell = true;
    TableCell {
        alignment: Alignment::None,
        span,
        children: inline::parse(source, &[line], options),
    }
}
