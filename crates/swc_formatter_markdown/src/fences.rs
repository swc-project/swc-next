use std::borrow::Cow;

use swc_next_formatter_core::{LabelId, LineEnding, Writer};
use swc_next_formatter_host::{DispatchOutcome, EmbeddedError, InputKind};
use swc_next_markdown_parser::{Block, Code, Fence};

use crate::{
    BlankPrefix, DeferredBlock, EmbeddedBlock, FenceSlot, Formatter, Prefix,
    blocks::write_source_lines, link_text,
};

#[derive(Clone, Copy)]
struct FenceInfo<'source> {
    head: &'source str,
    meta: Option<&'source str>,
    marker: u8,
}

impl<'a> FenceInfo<'a> {
    fn short(self) -> &'static str {
        if self.marker == b'`' { "```" } else { "~~~" }
    }

    fn write(
        self,
        writer: &mut Writer<'a>,
        delimiter: impl Fn(&mut Writer<'a>),
        body: impl FnOnce(&mut Writer<'a>),
    ) {
        delimiter(writer);
        if self.head.starts_with(char::from(self.marker)) {
            writer.space();
        }
        writer.text(self.head);
        if let Some(meta) = self.meta {
            writer.space();
            writer.text(meta);
        }
        body(writer);
        delimiter(writer);
    }
}

/// The parent owns both the fence syntax and the lines around the guest.
#[derive(Clone, Copy)]
pub struct FenceLayout<'a> {
    info: FenceInfo<'a>,
    /// Some containers need a preprinted body to preserve their blank rows.
    pub literal_width: Option<u16>,
}

impl<'a> FenceLayout<'a> {
    /// Labels are local to this template. Both delimiters use 0, the guest uses 1.
    pub fn write_template(self, writer: &mut Writer<'a>) {
        self.write(
            writer,
            |writer| writer.label(LabelId(0), |writer| writer.text(self.info.short())),
            |writer| writer.label(LabelId(1), |_| {}),
        );
    }

    fn write(
        self,
        writer: &mut Writer<'a>,
        delimiter: impl Fn(&mut Writer<'a>),
        guest: impl FnOnce(&mut Writer<'a>),
    ) {
        writer.mark_as_root(|writer| {
            self.info.write(writer, delimiter, |writer| {
                writer.hard_line();
                guest(writer);
                if self.literal_width.is_some() {
                    writer.literal_line_with_indent();
                } else {
                    writer.hard_line();
                }
            });
        });
    }
}

impl<'a> Formatter<'a, '_, '_> {
    fn fence_info(&self, head: &'a str, meta: Option<&'a str>) -> FenceInfo<'a> {
        // Tildes can be written directly inside a template and can enclose any info string.
        let marker = if self.context.input_kind() == InputKind::Fragment
            || head.contains('`')
            || meta.is_some_and(|text| text.contains('`'))
        {
            b'~'
        } else {
            b'`'
        };
        FenceInfo { head, meta, marker }
    }
}

#[derive(Clone, Copy)]
enum CodeLayout {
    Fence,
    Indented,
}

impl<'a> Formatter<'a, '_, '_> {
    pub(super) fn fence(
        &mut self,
        block: &Block,
        fence: &Fence,
        writer: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let mut keep_spelling = false;
        let mut decode = |span, is_language| {
            let field = link_text::decoded(self.text(span));
            let text = match field.value {
                Cow::Borrowed(text) => return text,
                Cow::Owned(text) => text,
            };
            // The parser splits and trims fields before decoding escapes and references.
            let padding = [' ', '\t'];
            let changes_field = if is_language {
                text.contains(padding)
            } else {
                text.starts_with(padding) || text.ends_with(padding)
            };
            keep_spelling |= field.requires_source_spelling
                || changes_field
                || matches!(link_text::decoded(&text).value, Cow::Owned(_));
            self.context.allocator().alloc_str(&text)
        };
        let language = fence.lang.map_or("", |span| decode(span, true));
        let meta = fence.meta.map(|span| decode(span, false));
        let source_info = fence
            .info
            .filter(|_| keep_spelling)
            .map(|span| self.text(span));
        let info = match source_info {
            Some(raw) => self.fence_info(raw, None),
            None => self.fence_info(language, meta),
        };
        let code = &fence.code;

        if language.is_empty() {
            self.source_fence(writer, info, code);
            return Ok(());
        }

        let layout = FenceLayout {
            info,
            literal_width: matches!(self.blank_prefix, BlankPrefix::QuotedFootnote).then(|| {
                usize::from(self.context.print_options().line_width)
                    .saturating_sub(self.prefix_columns)
                    .max(1) as u16
            }),
        };
        if let Some(slots) = self.slots.as_mut() {
            let id = LabelId(u32::try_from(slots.len()).map_err(EmbeddedError::new)?);
            slots.push(DeferredBlock {
                block: EmbeddedBlock::Fence(FenceSlot {
                    start: block.span.start,
                    end: block.span.end,
                    language: language.to_string(),
                    meta: meta.map(str::to_string),
                    source_info: source_info.map(str::to_owned),
                    body: code.value.clone(),
                }),
                fence: Some(layout),
            });
            writer.label(id, |writer| {
                self.source_fence(writer, info, code);
            });
            return Ok(());
        }

        match self
            .context
            .embed_text_with(language, InputKind::Document, |arena| {
                arena.alloc_str(&code.value)
            })? {
            DispatchOutcome::Formatted(guest) => {
                let guest = guest.strip_trailing_hardline().replace_end_of_line();
                // A guest hard line trims its preceding indentation. Lay out
                // the logical body first when that would terminate a container.
                if let Some(width) = layout.literal_width {
                    let mut options = self.context.print_options();
                    options.line_ending = LineEnding::Lf;
                    options.line_width = width;
                    let body = guest.print(options);
                    let delimiter = self.delimiter(info, maximum_run(&body, info.marker));
                    layout.write(
                        writer,
                        |writer| writer.text(delimiter),
                        |writer| write_source_lines(writer, &body),
                    );
                } else {
                    // An enclosing document may choose a narrower layout than the
                    // one requested here. Protect every layout the guest can emit.
                    let longest = guest.max_punctuation_run(info.marker);
                    // Repeated shared fragments can exceed the size of a single
                    // Doc string even when the source itself is small.
                    if longest >= u32::MAX as usize {
                        self.source_fence(writer, info, code);
                        return Ok(());
                    }
                    let delimiter = self.delimiter(info, longest);
                    layout.write(
                        writer,
                        |writer| writer.text(delimiter),
                        |writer| writer.write_doc(&guest),
                    );
                }
            }
            DispatchOutcome::Fallback(_) => {
                self.source_fence(writer, info, code);
            }
        }
        Ok(())
    }

    pub(super) fn unlabelled_fence(&self, code: &Code, writer: &mut Writer<'a>) {
        self.source_fence(writer, self.fence_info("", None), code);
    }

    fn source_fence(&self, writer: &mut Writer<'a>, info: FenceInfo<'a>, code: &Code) {
        let delimiter = self.delimiter(info, maximum_run(&code.value, info.marker));
        info.write(
            writer,
            |writer| writer.text(delimiter),
            |writer| self.write_code_lines(writer, code, CodeLayout::Fence),
        );
    }

    pub(super) fn indented_code(&mut self, code: &Code, writer: &mut Writer<'a>) {
        writer.text("    ");
        self.aligned(Prefix::Indent("    "), writer, |formatter, writer| {
            formatter.write_code_lines(writer, code, CodeLayout::Indented);
        });
    }

    fn delimiter(&self, info: FenceInfo<'_>, longest: usize) -> &'a str {
        let short = info.short();
        if longest < short.len() {
            short
        } else {
            self.context
                .allocator()
                .alloc_str(&short[..1].repeat(longest + 1))
        }
    }

    fn write_code_lines(&self, writer: &mut Writer<'a>, code: &Code, layout: CodeLayout) {
        let fenced = matches!(layout, CodeLayout::Fence);
        let mut lines = code.value.split('\n');
        // Zero lines and one blank line have the same cooked value.
        if code.value.is_empty() && code.lines.is_empty() {
            let _ = lines.next();
        }
        let mut previous = None;
        for line in lines {
            if fenced || previous.is_some() {
                self.line_after_code(writer, previous.unwrap_or_default());
            }
            writer.text_copied(line);
            previous = Some(line);
        }
        if fenced {
            self.line_after_code(writer, previous.unwrap_or_default());
        }
    }

    fn line_after_code(&self, writer: &mut Writer<'_>, previous: &str) {
        if previous.is_empty() {
            self.blank_line(writer);
        } else {
            writer.literal_line_with_indent();
        }
    }
}

fn maximum_run(source: &str, marker: u8) -> usize {
    let mut bytes = source.as_bytes();
    let mut longest = 0;
    while let Some(start) = memchr::memchr(marker, bytes) {
        let run = &bytes[start..];
        let width = run.iter().take_while(|&&byte| byte == marker).count();
        longest = longest.max(width);
        bytes = &run[width..];
    }
    longest
}
