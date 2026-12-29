//! Keep list indentation decisions in the Doc. For column-independent
//! contents, only the marker gap and continuation alignment vary.

use swc_next_formatter_core::{Fragment, IndentWidth, Writer};
use swc_next_formatter_host::EmbeddedError;

use super::{HangingIndent, ItemSpacing, MarkerLayout};
use crate::Formatter;

pub(super) struct ListSpacing<'a> {
    max_leading: [u8; IndentWidth::MAX as usize + 1],
    // Consecutive single-line items with equal-width markers have the same
    // padding and leave the same limits for the next marker.
    padding: Option<(usize, Fragment<'a>)>,
}

impl ListSpacing<'_> {
    pub(super) fn new(first_limit: usize) -> Self {
        Self {
            max_leading: [first_limit as u8; IndentWidth::MAX as usize + 1],
            padding: None,
        }
    }

    pub(super) fn fixed_limit(&mut self, limit: u8) {
        self.max_leading.fill(limit);
    }
}

impl<'a> Formatter<'a, '_, '_> {
    pub(super) fn aligned_item(
        &mut self,
        writer: &mut Writer<'a>,
        marker: MarkerLayout,
        spacing: &mut ListSpacing<'a>,
        body: Fragment<'a>,
    ) -> Result<(), EmbeddedError> {
        if body.has_line_breaks() {
            return self.item_variants(writer, marker, spacing, |_, w, columns| {
                w.text(&"    "[..columns.padding]);
                w.align_spaces(columns.indent(), |w| w.write_fragment(body));
                Ok(())
            });
        }

        self.aligned_gap(writer, marker, spacing)?;
        writer.write_fragment(body);
        Ok(())
    }

    pub(super) fn aligned_gap(
        &mut self,
        writer: &mut Writer<'a>,
        marker: MarkerLayout,
        spacing: &mut ListSpacing<'a>,
    ) -> Result<(), EmbeddedError> {
        // Only the gap after the marker varies when the body cannot break.
        let width = marker.width;
        let spaces = if let Some((previous, spaces)) = spacing.padding
            && previous == width
        {
            spaces
        } else {
            let (spaces, ()) = writer.record_with_value(|w| {
                self.item_variants(w, marker, spacing, |_, w, columns| {
                    w.text(&"    "[..columns.padding]);
                    Ok(())
                })
            })?;
            spacing.padding = Some((width, spaces));
            spaces
        };
        writer.write_fragment(spaces);
        Ok(())
    }

    #[inline]
    pub(super) fn item_variants(
        &mut self,
        writer: &mut Writer<'a>,
        marker: MarkerLayout,
        layout: &mut ListSpacing<'a>,
        write: impl Fn(&mut Self, &mut Writer<'a>, ItemSpacing) -> Result<(), EmbeddedError>,
    ) -> Result<(), EmbeddedError> {
        layout.padding = None;
        // Keep the next marker outside this item's content column.
        let next_limit = |columns: ItemSpacing| {
            columns.indent().saturating_sub(1).min(marker.leading_limit) as u8
        };
        if let Some(columns) = marker.fixed_spacing() {
            layout.fixed_limit(next_limit(columns));
            return write(self, writer, columns);
        }
        let last = marker
            .last_width()
            .clamp(*self.tab_widths.start(), *self.tab_widths.end());
        let max_leading = &mut layout.max_leading;
        let spacing = |width: u8| {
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
        self.indent_variants(writer, last, spacing, write)
    }

    pub(in crate::blocks) fn hanging_block(
        &mut self,
        writer: &mut Writer<'a>,
        hanging: HangingIndent,
        content: Fragment<'a>,
    ) -> Result<(), EmbeddedError> {
        // A neutral fragment has no line breaks. Keep it after the conditional
        // gap so the variants only encode the spaces before the block.
        let unbreakable = content.try_neutral().is_some();
        self.indent_variants(
            writer,
            (hanging.base + 4).clamp(*self.tab_widths.start(), *self.tab_widths.end()),
            |width| hanging.columns(width.into()),
            |_, w, n| {
                w.text(&"   "[..n]);
                if !unbreakable {
                    w.align_spaces(n, |w| w.write_fragment(content));
                }
                Ok(())
            },
        )?;
        if unbreakable {
            writer.write_fragment(content);
        }
        Ok(())
    }

    fn indent_variants<T: Copy + PartialEq>(
        &mut self,
        writer: &mut Writer<'a>,
        last: u8,
        mut spacing: impl FnMut(u8) -> T,
        write: impl Fn(&mut Self, &mut Writer<'a>, T) -> Result<(), EmbeddedError>,
    ) -> Result<(), EmbeddedError> {
        let widths = self.tab_widths.clone();
        let start = *widths.start();
        let mut end = *widths.end();
        debug_assert!(widths.contains(&last));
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
