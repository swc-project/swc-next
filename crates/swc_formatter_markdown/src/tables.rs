use std::{borrow::Cow, convert::Infallible};

use crate::document::{Block, Table};
use swc_next_formatter_core::{Fragment, GroupRequest, Writer, measure_text_width};
use swc_next_markdown_parser::Alignment;

use crate::{Formatter, ProseWrap};

const MIN_COLUMN_WIDTH: usize = 3;
// Measure the formatted cells without alignment so the decision is stable
// when the source already contains padding. A compact cell adds two spaces
// and a separator. Allow ordinary uneven columns ample room to align.
const MAX_PADDING_RATIO: usize = 8;

struct Cell<'a> {
    text: Cow<'a, str>,
    width: usize,
}

fn excessive_padding(table: &Table, cells: &[Cell<'_>], widths: &[usize]) -> bool {
    let compact = cells.iter().map(|cell| cell.width + 3).sum::<usize>();
    let mut budget = compact.saturating_mul(MAX_PADDING_RATIO);
    // Count only cells present in each row. Missing cells aren't printed.
    let columns = table.rows().flat_map(|row| &widths[..row.len()]);
    for (cell, &width) in cells.iter().zip(columns) {
        let Some(remaining) = budget.checked_sub(width - cell.width) else {
            return true;
        };
        budget = remaining;
    }
    false
}

struct ConditionalPadding<'a> {
    spaces: &'a str,
    runs: Vec<Option<Fragment<'a>>>,
}

impl<'a> ConditionalPadding<'a> {
    // A single wide cell should not make every short row measure and
    // serialize a long span of padding. Share whole chunks across rows.
    const CHUNK: usize = 256;

    fn write(&mut self, writer: &mut Writer<'a>, count: usize) {
        if count >= Self::CHUNK {
            let chunks = count / Self::CHUNK;
            let part = self.runs[chunks - 1].get_or_insert_with(|| {
                writer
                    .record_with_value(|w| {
                        w.if_flat(&self.spaces[..chunks * Self::CHUNK]);
                        Ok::<_, Infallible>(())
                    })
                    .unwrap()
                    .0
            });
            writer.write_fragment(*part);
        }
        writer.if_flat(&self.spaces[..count % Self::CHUNK]);
    }
}

impl<'a> Formatter<'a, '_, '_> {
    pub(super) fn table(&self, block: &Block, table: &Table, writer: &mut Writer<'a>) {
        let mut widths = vec![MIN_COLUMN_WIDTH; table.header().len()];
        let mut cells = Vec::with_capacity(table.cell_count());
        for row in table.rows() {
            if widths.len() < row.len() {
                widths.resize(row.len(), MIN_COLUMN_WIDTH);
            }
            for (cell, widest) in row.iter().zip(&mut widths) {
                let text = self.table_cell_text(block, cell);
                let width = measure_text_width(&text);
                *widest = (*widest).max(width);
                cells.push(Cell { text, width });
            }
        }
        let aligned_width = widths.iter().map(|width| width + 3).sum::<usize>() + 1;
        // An outlier in a tall table can otherwise produce quadratic output
        // before the printer even has a chance to choose the compact layout.
        let widest = widths.iter().copied().max().unwrap_or(0);
        let compact = widest > 3 * MAX_PADDING_RATIO && excessive_padding(table, &cells, &widths);
        let responsive = !compact && self.prose_wrap == ProseWrap::Never;
        let scope = responsive.then(|| {
            // Break the parent, but let the header choose one padding mode for
            // the whole table. The other line breaks must not force that group.
            writer.break_parent();
            writer.begin_group(GroupRequest::Auto, None)
        });
        let mut buffer = String::with_capacity(aligned_width);
        let padding = " ".repeat(if compact { 1 } else { 1 + widest });
        // The compact and aligned delimiters coincide at the minimum width.
        // Wider columns keep their padding separate so that one long cell
        // cannot expand every other row in the document.
        let minimum_widths = responsive && widest == MIN_COLUMN_WIDTH;
        let mut conditional = responsive.then(|| ConditionalPadding {
            spaces: self.context.allocator().alloc_str(&padding),
            runs: vec![None; padding.len() / ConditionalPadding::CHUNK],
        });
        let line = if responsive {
            Writer::hard_line_without_break_parent
        } else {
            Writer::hard_line
        };
        // Reserve a text and a break per row, then allow for the alternate
        // row text or the splits around individual conditional spaces.
        let rows = table.rows().len();
        let extra = if minimum_widths {
            rows + 2 * table.header().len()
        } else if responsive {
            2 * table.cell_count()
        } else {
            0
        };
        writer.reserve_instructions(2 * rows + extra + 6);
        let mut remaining = cells.as_slice();
        for (index, source_row) in table.rows().enumerate() {
            // Rows can be wider or narrower than the header.
            let (row, rest) = remaining.split_at(source_row.len());
            remaining = rest;
            let header = index == 0;
            if !header {
                line(writer);
            }
            // If every cell would split, choose the entire row at once.
            // The header still measures the full table, including missing columns.
            let whole_row = minimum_widths
                && !header
                && row.len() > 1
                && row.iter().all(|cell| cell.width < MIN_COLUMN_WIDTH);
            let mut pad = |buffer: &mut String, extra: usize| {
                if extra == 0 {
                    buffer.push(' ');
                } else if !whole_row && let Some(padding) = &mut conditional {
                    buffer.push(' ');
                    writer.text_copied(buffer);
                    buffer.clear();
                    padding.write(writer, extra);
                } else {
                    buffer.push_str(&padding[..1 + extra]);
                }
            };
            buffer.clear();
            buffer.push('|');
            for (column, cell) in row.iter().enumerate() {
                let extra = if compact {
                    0
                } else {
                    widths[column] - cell.width
                };
                let before = match table.alignment(column) {
                    Alignment::Right => extra,
                    Alignment::Center => extra / 2,
                    _ => 0,
                };
                pad(&mut buffer, before);
                buffer.push_str(&cell.text);
                pad(&mut buffer, extra - before);
                buffer.push('|');
            }
            if responsive && header && row.len() < widths.len() {
                // The first line determines the group mode. Account for columns
                // found only in the body. The following hard line trims the spaces.
                let tail = widths[row.len()..].iter().map(|w| w + 3).sum::<usize>();
                buffer.extend(std::iter::repeat_n(' ', tail));
            }
            if whole_row {
                writer.if_flat(self.context.allocator().alloc_str(&buffer));
                compact_row(&mut buffer, row);
                writer.if_break(self.context.allocator().alloc_str(&buffer));
            } else {
                writer.text_copied(&buffer);
            }
            if header {
                line(writer);
                delimiter_row(&mut buffer, table, &widths, compact);
                if responsive && !minimum_widths {
                    writer.if_flat(self.context.allocator().alloc_str(&buffer));
                    delimiter_row(&mut buffer, table, &widths, true);
                    writer.if_break(self.context.allocator().alloc_str(&buffer));
                } else {
                    writer.text_copied(&buffer);
                }
            }
        }
        if let Some(scope) = scope {
            writer.end_group(scope);
        }
    }
}

fn compact_row(buffer: &mut String, row: &[Cell<'_>]) {
    buffer.clear();
    buffer.push('|');
    for cell in row {
        buffer.push(' ');
        buffer.push_str(&cell.text);
        buffer.push_str(" |");
    }
}

fn delimiter_row(buffer: &mut String, table: &Table, widths: &[usize], compact: bool) {
    buffer.clear();
    buffer.push('|');
    for (alignment, &width) in table.alignments().zip(widths) {
        let (left, right) = match alignment {
            Alignment::None => ('-', '-'),
            Alignment::Left => (':', '-'),
            Alignment::Right => ('-', ':'),
            Alignment::Center => (':', ':'),
        };
        let middle = if compact { 1 } else { width - 2 };
        buffer.push(' ');
        buffer.push(left);
        buffer.extend(std::iter::repeat_n('-', middle));
        buffer.push(right);
        buffer.push_str(" |");
    }
}
