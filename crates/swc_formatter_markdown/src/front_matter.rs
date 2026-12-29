use crate::document::{Block, BlockKind};
use swc_next_formatter_core::{LabelId, Writer};
use swc_next_formatter_host::{EmbeddedError, FrontMatter, FrontMatterSlot, write_front_matter};
use swc_next_markdown_parser::{
    FrontMatter as ParsedFrontMatter,
    syntax::{front_matter_opener, is_front_matter_closing_line},
};

use crate::{Formatter, bridge::deferred_front_matter};

impl<'a> Formatter<'a, '_, '_> {
    pub(super) fn preserve_prose_start(
        &self,
        block: &Block,
        text: &str,
        more_fragments: bool,
        writer: &mut Writer<'a>,
    ) {
        if text.starts_with('\u{feff}') {
            // At byte zero the parser would consume this literal character as a file BOM.
            writer.literal_line_with_indent();
            return;
        }
        if !text.starts_with(['-', '+']) {
            return;
        }
        let line = text.split(['\r', '\n']).next().unwrap_or(text);
        let Some((opening, language)) =
            front_matter_opener(line, self.document.syntax().extensions.front_matter)
        else {
            return;
        };
        if line.bytes().all(|b| b == b'-') {
            // A bare hyphen run would also become a thematic break after wrapping.
            writer.text("\\");
            return;
        }

        let heading_closes = matches!(&block.kind, BlockKind::Heading(heading)
        if heading.closing.is_some_and(|span| {
            is_front_matter_closing_line(self.text(span), opening, language)
        }));
        // An opener on the only printed line has nothing to close it.
        if more_fragments
            || line.len() != text.len()
            || heading_closes
            || self
                .document
                .blocks
                .iter()
                .rev()
                .find(|block| !matches!(block.kind, BlockKind::Blank))
                .is_some_and(|last| !std::ptr::eq(last, block))
        {
            writer.literal_line_with_indent();
        }
    }

    pub(super) fn front_matter(
        &mut self,
        block: &Block,
        matter: &ParsedFrontMatter,
        writer: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let start = block.span().start;
        let header = FrontMatter {
            raw: self.text(start..matter.closing.end),
            delimiter: self.text(matter.opening),
            tag: self
                .text(matter.opening.end..block.lines[0].content.end)
                .trim(),
            body: self.text(matter.body),
            closing: self.text(matter.closing),
        };
        let Some(slots) = &mut self.slots else {
            return write_front_matter(writer, self.context, header, None);
        };
        let label = LabelId(u32::try_from(slots.len()).map_err(EmbeddedError::new)?);
        let mut slot = FrontMatterSlot::new(label);
        write_front_matter(writer, self.context, header, Some(&mut slot))?;
        if let Some(block) = deferred_front_matter(slot, start)? {
            slots.push(block);
        }
        Ok(())
    }
}
