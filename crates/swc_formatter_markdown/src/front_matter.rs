use swc_next_formatter_core::{LabelId, LineEnding, PrintOptions, Writer};
use swc_next_formatter_host::{DispatchOutcome, EmbeddedError, InputKind};
use swc_next_markdown_parser::{
    Block, BlockKind, FrontMatter, front_matter_opener, is_front_matter_closing_line,
};

use crate::{
    EmbeddedBlock, Formatter,
    blocks::{write_borrowed_lines, write_source_lines},
};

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
        let Some((opening, language)) = front_matter_opener(line, self.document.dialect()) else {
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
        matter: &FrontMatter,
        writer: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let delimiter = self.text(matter.opening);
        let explicit = self
            .text(matter.opening.end..block.lines[0].content.end)
            .trim();
        let language = match (explicit, delimiter) {
            ("", "---") => "yaml",
            ("", "+++") => "toml",
            (name, _) => name,
        };
        let raw = self.text(block.span().start..matter.closing.end);
        if !matches!(language, "yaml" | "toml") {
            write_borrowed_lines(writer, raw);
            return Ok(());
        }
        let body = || block.logical_text(self.document.source, matter.body);
        let closing = self.text(matter.closing);
        if let Some(slots) = &mut self.slots {
            let label = LabelId(u32::try_from(slots.len()).map_err(EmbeddedError::new)?);
            slots.push(crate::DeferredBlock {
                block: EmbeddedBlock::FrontMatter {
                    start: block.span().start as usize,
                    end: matter.closing.end as usize,
                    language: language.to_owned(),
                    opening: format!("{delimiter}{explicit}"),
                    closing: closing.to_owned(),
                    body: body(),
                },
                fence: None,
            });
            writer.label(label, |writer| write_borrowed_lines(writer, raw));
            return Ok(());
        }
        let outcome = self
            .context
            .embed_text_with(language, InputKind::Document, |arena| {
                arena.alloc_str(&body())
            })?;
        let formatted = match outcome {
            // Front matter starts at the document root. Let the guest own
            // all its line endings, including those inside a final scalar.
            DispatchOutcome::Formatted(doc) => Some(doc.print(PrintOptions {
                line_ending: LineEnding::Lf,
                ..self.context.print_options()
            })),
            DispatchOutcome::Fallback(_) => None,
        };
        let Some(formatted) = formatted.filter(|body| {
            !body
                .split(['\r', '\n'])
                .any(|line| is_front_matter_closing_line(line, delimiter, explicit))
        }) else {
            write_borrowed_lines(writer, raw);
            return Ok(());
        };
        writer.mark_as_root(|writer| {
            writer.text(delimiter);
            writer.text(explicit);
            writer.hard_line();
            write_source_lines(writer, &formatted);
            if !formatted.is_empty() && !formatted.ends_with(['\r', '\n']) {
                writer.literal_line();
            }
            writer.text(closing);
        });
        Ok(())
    }
}
