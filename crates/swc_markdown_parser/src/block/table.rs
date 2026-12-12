use smallvec::SmallVec;

use super::{Parser, can_continue, complete_html_tag, list_marker, trim, visible};
use crate::{Alignment, BlockKind, SourceLine, Span, Table, TableCell, inline};

impl Parser<'_> {
    pub(super) fn table(&mut self, lines: &[SourceLine], header: Header) -> (usize, BlockKind) {
        let source = self.source;
        let mut cells = |line, spans: CellSpans| {
            spans
                .into_iter()
                .map(|span| table_cell(source, line, span, self.inline_options()))
                .collect()
        };
        let rows: Vec<_> = lines[2..]
            .iter()
            .copied()
            .take_while(|&line| is_body_row(source, line))
            .map(|line| cells(line, cell_spans(source, line.content)))
            .collect();
        (
            2 + rows.len(),
            BlockKind::Table(Table {
                header: cells(lines[0], header.cells),
                delimiter: lines[1].content,
                alignments: header.alignments,
                rows,
            }),
        )
    }
}

type CellSpans = SmallVec<[Span; 4]>;
pub(super) struct Header {
    cells: CellSpans,
    alignments: SmallVec<[Alignment; 4]>,
}

fn cell_spans(source: &str, span: Span) -> CellSpans {
    let span = trim(source, span);
    let bytes = span.text(source).as_bytes();
    if bytes.is_empty() {
        return CellSpans::new();
    }
    let mut cells = CellSpans::new();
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
                cells.push(trim(source, Span::new(span.start + begin, span.start + p)));
                begin = p + 1;
            }
            _ => {}
        }
        p += 1;
    }
    if begin < bytes.len() || cells.is_empty() {
        cells.push(trim(source, Span::new(span.start + begin, span.end)));
    }
    cells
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
    let delimiter = visible(source, delimiter)?.content.text(source);
    let header = visible(source, header)?.content;
    if !(delimiter.contains(['|', ':']) || header.text(source).contains('|')) {
        return None;
    }
    let alignments: SmallVec<[Alignment; 4]> =
        table_alignments(delimiter).collect::<Option<_>>()?;
    let cells = cell_spans(source, header);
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
        span,
        children: inline::parse(source, &[line], options),
    }
}
