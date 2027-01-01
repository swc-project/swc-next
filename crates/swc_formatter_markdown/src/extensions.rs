use crate::document::{Block, BlockKind};
use swc_next_formatter_core::Writer;
use swc_next_formatter_host::EmbeddedError;
use swc_next_markdown_parser::{BlockMath, Dialect, SourceLine, Span};

use crate::{
    Formatter, Prefix, ProseWrap,
    blocks::{Container, InlinePlacement},
};

impl<'a> Formatter<'a, '_, '_> {
    // Replacing a short or tabbed margin with four spaces can change the
    // boundary of a footnote or the value of a literal inside it.
    pub(super) fn irregular_footnote_blank(&self, line: SourceLine) -> bool {
        let raw = self.text(line.raw_content());
        !raw.is_empty() && !raw.starts_with("    ") && raw.trim_matches([' ', '\t']).is_empty()
    }

    pub(super) fn footnote(
        &mut self,
        label: Span,
        blocks: &[Block],
        lines: &[SourceLine],
        continuation: &'a str,
        in_item: bool,
        writer: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        // A partial margin can end the definition in another reader.
        if lines.iter().skip(1).any(|&line| {
            self.irregular_footnote_blank(line) && line.indent(self.document.source) < 4
        }) {
            self.footnote_source(lines, writer);
            return Ok(());
        }
        // Verbatim lines carry their original indent. A formatted definition
        // needs the item's continuation indent on its opening line only.
        writer.text(continuation);
        writer.text("[^");
        writer.text(self.text(label));
        writer.text("]:");
        let mut children = blocks
            .iter()
            .filter(|b| !matches!(b.kind, BlockKind::Blank));
        let Some(first) = children.next() else {
            return Ok(());
        };
        writer.space();
        let wrap = self.prose_wrap;
        // An empty definition marker or a blank between footnote blocks
        // can make the enclosing MDX list item loose.
        let preserve_gaps = in_item && self.document.syntax().dialect == Dialect::Mdx;
        self.aligned(Prefix::Footnote, writer, |formatter, writer| {
            if !preserve_gaps
                && let BlockKind::Paragraph(nodes) = &first.kind
                && children.next().is_none()
                && wrap != ProseWrap::Always
            {
                let nodes = formatter.document.inlines(*nodes);
                if wrap == ProseWrap::Preserve && first.lines.len() > 1 {
                    // A folded link can leave a single printed line even when its
                    // source spans several. Only a retained break moves the body.
                    let (paragraph, ()) = writer.record_with_value(|writer| {
                        formatter.inlines(first, nodes, wrap, InlinePlacement::Body, writer);
                        Ok::<_, EmbeddedError>(())
                    })?;
                    if paragraph.has_intrinsic_lines() {
                        writer.hard_line();
                    }
                    writer.write_fragment(paragraph);
                } else {
                    formatter.inlines(first, nodes, wrap, InlinePlacement::Body, writer);
                }
            } else {
                if preserve_gaps && first.lines[0].raw.start != lines[0].raw.start {
                    writer.hard_line();
                }
                formatter.blocks(
                    blocks,
                    Container::Footnote {
                        lines,
                        preserve_gaps,
                    },
                    writer,
                )?;
            }
            Ok(())
        })
    }

    pub(super) fn footnote_source(&self, lines: &[SourceLine], writer: &mut Writer<'a>) {
        for (index, line) in lines.iter().enumerate() {
            if index != 0 {
                writer.literal_line_with_indent();
            }
            if line.raw_content().is_empty() {
                writer.trim();
            } else {
                writer.text(&"    "[..usize::from(line.virtual_spaces)]);
                writer.text(self.text(line.content));
            }
        }
    }

    // Padding needed to keep a body line containing only "$$" past the closing
    // fence's three-column limit, for each possible position in a tab stop.
    pub(super) fn math_padding(&self, body: &[SourceLine]) -> [usize; 4] {
        let mut padding = [0; 4];
        for (width, line, indent) in self.math_body_runs(body) {
            if width == 2 && indent < 4 {
                for (column, pad) in padding.iter_mut().enumerate() {
                    if line.with_column(column).indent(self.document.source) < 4 {
                        *pad = (*pad).max(4 - indent);
                    }
                }
            }
        }
        padding
    }

    pub(super) fn block_math(
        &self,
        block: &Block,
        meta: Option<Span>,
        body: &[SourceLine],
        continuation: &'a str,
        writer: &mut Writer<'a>,
    ) {
        let paired = self.document.syntax().extensions.block_math == BlockMath::Paired;
        let (width, padding) = if paired {
            // Keep a body line containing only "$$" indented past a closing fence.
            let required = self.math_padding(body)[self.prefix_columns % 4];
            let padding = if required == 0 {
                continuation
            } else {
                let indent = block.lines[0]
                    .indent(self.document.source)
                    .max(required)
                    .min(3);
                &"   "[..indent]
            };
            (2, padding)
        } else {
            // A standalone run inside the body must not become the closing marker.
            let width = self
                .math_body_runs(body)
                .filter(|&(_, _, indent)| {
                    indent <= 3 || self.document.syntax().dialect == Dialect::Mdx
                })
                .map(|(width, _, _)| width)
                .max()
                .unwrap_or(1)
                + 1;
            (width, continuation)
        };
        let marker = if width == 2 {
            "$$"
        } else {
            self.context.allocator().alloc_str(&"$".repeat(width))
        };

        writer.text(padding);
        writer.align_spaces(padding.len(), |writer| {
            writer.text(marker);
            if let Some(meta) = meta {
                writer.space();
                writer.text(self.text(meta));
            }
            writer.hard_line();
            if body.len() > 1
                || body.first().is_some_and(|l| {
                    !self
                        .text(l.content)
                        .trim_end_matches([' ', '\t'])
                        .is_empty()
                })
            {
                for line in body {
                    writer.text(&"    "[..usize::from(line.virtual_spaces)]);
                    writer.text(self.text(line.content));
                    if paired {
                        writer.literal_line_with_indent();
                    } else {
                        self.blank_line(writer);
                    }
                }
            }
            writer.text(marker);
        });
    }

    fn math_body_runs<'b>(
        &'b self,
        body: &'b [SourceLine],
    ) -> impl Iterator<Item = (usize, SourceLine, usize)> + 'b {
        body.iter().filter_map(|line| {
            let text = self.text(line.content).trim_end_matches([' ', '\t']);
            let run = text.trim_start_matches([' ', '\t']);
            let indent = text.len() - run.len() + usize::from(line.virtual_spaces);
            (!run.is_empty() && run.bytes().all(|b| b == b'$')).then_some((
                run.len(),
                *line,
                indent,
            ))
        })
    }
}
