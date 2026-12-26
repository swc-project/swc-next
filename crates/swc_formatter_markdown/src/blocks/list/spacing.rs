//! Choose list marker spacing and continuation alignment at print time.

use swc_next_formatter_core::{IndentWidth, Writer};
use swc_next_formatter_host::EmbeddedError;

use super::{ItemSpacing, MarkerLayout};
use crate::Formatter;

impl<'a> Formatter<'a, '_, '_> {
    pub(super) fn item_variants(
        &mut self,
        writer: &mut Writer<'a>,
        marker: MarkerLayout,
        max_leading: &mut [u8; IndentWidth::MAX as usize + 1],
        write: impl Fn(&mut Self, &mut Writer<'a>, ItemSpacing) -> Result<(), EmbeddedError>,
    ) -> Result<(), EmbeddedError> {
        // Keep the next marker outside this item's content column.
        let next_limit = |columns: ItemSpacing| {
            columns.indent().saturating_sub(1).min(marker.leading_limit) as u8
        };
        if let Some(columns) = marker.fixed_spacing() {
            max_leading.fill(next_limit(columns));
            return write(self, writer, columns);
        }
        let widths = self.tab_widths.clone();
        let start = *widths.start();
        let mut end = *widths.end();
        let last = end.min(marker.last_width()).max(start);
        let mut spacing = |width: u8| {
            let index = usize::from(width);
            let columns = marker.spacing(index, usize::from(max_leading[index]));
            let limit = next_limit(columns);
            if width == last {
                max_leading[index..].fill(limit);
            } else {
                max_leading[index] = limit;
            }
            columns
        };
        let mut columns = spacing(last);
        let mut tail = None;
        // Adjacent widths with the same placement share a branch. Descendants
        // only consider the widths in that branch, even for nested lists.
        for width in (start..last).rev() {
            let next = spacing(width);
            if next == columns {
                continue;
            }
            self.tab_widths = width + 1..=end;
            let (part, ()) = writer.record_with_value(|w| write(self, w, columns))?;
            tail = Some(if let Some(rest) = tail {
                writer
                    .record_with_value(|w| {
                        w.if_indent_width(self.tab_widths.clone(), part, rest);
                        Ok::<_, EmbeddedError>(())
                    })?
                    .0
            } else {
                part
            });
            end = width;
            columns = next;
        }
        let Some(rest) = tail else {
            return write(self, writer, columns);
        };
        self.tab_widths = start..=end;
        let (first, ()) = writer.record_with_value(|w| write(self, w, columns))?;
        writer.if_indent_width(self.tab_widths.clone(), first, rest);
        self.tab_widths = widths;
        Ok(())
    }
}
