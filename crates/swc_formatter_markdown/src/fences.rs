use std::borrow::Cow;

use crate::document::{Block, Document};
use swc_next_formatter_core::{Doc, LabelId, LineEnding, Writer};
use swc_next_formatter_host::{DispatchOutcome, EmbeddedError, InputKind};
use swc_next_markdown_parser::{Code, Fence};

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

/// How the surrounding Markdown container treats blank lines in a fence.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FenceBlankLines {
    /// There is no container prefix.
    Unindented,
    /// Ordinary line breaks trim trailing spaces. Literal lines keep them.
    Trim,
    /// Quoted footnotes require their full indentation even on empty lines.
    Preserve,
}

/// The parent owns both the fence syntax and the lines around the guest.
#[derive(Clone, Copy)]
pub struct FenceLayout<'a> {
    info: FenceInfo<'a>,
    /// Available columns after the Markdown container prefixes.
    pub body_width: u16,
    pub blank_lines: FenceBlankLines,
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
                // The guest owns the last line's content. This separator
                // places the closing delimiter on its own line.
                writer.literal_line_with_indent();
            });
        });
    }

    fn write_printed_body(self, writer: &mut Writer<'a>, mut body: &str) {
        if self.blank_lines != FenceBlankLines::Trim {
            write_source_lines(writer, body);
            return;
        }
        // The printer trimmed the temporary space only on ordinary blank
        // lines. The parent Doc will supply the real container prefix.
        while let Some((line, rest)) = body.split_once('\n') {
            if line.is_empty() {
                writer.hard_line();
            } else {
                writer.text_copied(line.strip_prefix(' ').unwrap_or(line));
                writer.literal_line_with_indent();
            }
            body = rest;
        }
        let last = body.strip_prefix(' ').unwrap_or(body);
        if last.is_empty() {
            writer.trim();
        } else {
            writer.text_copied(last);
        }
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

// The Markdown AST joins lines without their final terminator. A guest
// parses the complete document, including the last physical line ending.
fn fence_document<'a>(document: &Document<'a>, code: &Code) -> Cow<'a, str> {
    let Some((first, last)) = code.lines.first().zip(code.lines.last()) else {
        return Cow::Owned(code.value.clone());
    };
    let ending = last.ending();
    let terminated = !ending.is_empty();
    // Borrow a contiguous LF body unless the AST was edited or container
    // prefixes and line endings need normalization.
    let raw = document.text(first.content.start..ending.end);
    let value = if terminated {
        raw.strip_suffix('\n')
    } else {
        Some(raw)
    };
    if value == Some(code.value.as_str()) {
        return Cow::Borrowed(raw);
    }
    let mut body = String::with_capacity(code.value.len() + usize::from(terminated));
    body.push_str(&code.value);
    if terminated {
        body.push('\n');
    }
    Cow::Owned(body)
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

        if language.is_empty() || (self.slots.is_none() && !self.context.embedding_enabled()) {
            self.source_fence(writer, info, code);
            return Ok(());
        }

        let body = fence_document(self.document, code);
        let layout = FenceLayout {
            info,
            body_width: usize::from(self.context.print_options().line_width)
                .saturating_sub(self.prefix_columns)
                .max(1) as u16,
            blank_lines: match self.blank_prefix {
                BlankPrefix::QuotedFootnote => FenceBlankLines::Preserve,
                _ if self.prefix_columns > 0 => FenceBlankLines::Trim,
                _ => FenceBlankLines::Unindented,
            },
        };
        if let Some(slots) = self.slots.as_mut() {
            let id = LabelId(u32::try_from(slots.len()).map_err(EmbeddedError::new)?);
            slots.push(DeferredBlock {
                block: EmbeddedBlock::Fence(FenceSlot {
                    start: block.span().start,
                    end: block.span().end,
                    language: language.to_string(),
                    meta: meta.map(str::to_string),
                    source_info: source_info.map(str::to_owned),
                    body: body.into_owned(),
                }),
                fence: Some(layout),
            });
            writer.label(id, |writer| {
                self.source_fence(writer, info, code);
            });
            return Ok(());
        }

        let mut child_options = self.context.print_options();
        child_options.line_width = layout.body_width;
        let child = self.context.with_print_options(child_options);
        let (language, kind) = if self.document.dialect() == swc_next_markdown_parser::Dialect::Mdx
            && language.eq_ignore_ascii_case("jsx")
            && body.trim_start().starts_with('<')
        {
            ("mdx-jsx-code", InputKind::Fragment)
        } else {
            (language, InputKind::Document)
        };
        match child.embed_text(language, kind, body)? {
            DispatchOutcome::Formatted(guest) => {
                let guest = guest.strip_trailing_hardline().replace_end_of_line();
                // Measure and emit the same layout when the guest can produce
                // a delimiter. Literal lines also keep required blank prefixes.
                if layout.blank_lines == FenceBlankLines::Preserve
                    || guest.any_text(|text| text.as_bytes().contains(&info.marker))
                {
                    self.printed_fence(writer, layout, guest);
                } else {
                    layout.write(
                        writer,
                        |writer| writer.text(info.short()),
                        |writer| {
                            if guest.is_empty() && layout.blank_lines == FenceBlankLines::Trim {
                                writer.trim();
                            } else {
                                writer.write_doc(&guest);
                            }
                        },
                    );
                }
            }
            DispatchOutcome::Fallback(_) => {
                self.source_fence(writer, info, code);
            }
        }
        Ok(())
    }

    fn printed_fence(&self, writer: &mut Writer<'a>, layout: FenceLayout<'a>, guest: Doc<'a>) {
        let mut options = self.context.print_options();
        options.line_ending = LineEnding::Lf;
        options.line_width = layout.body_width;
        let body = if layout.blank_lines == FenceBlankLines::Trim {
            // A single space records whether the guest trims a blank line.
            // Give that space its own column, even in very narrow containers.
            options.line_width += 1;
            let mut projected = Writer::new(self.context.allocator());
            projected.text(" ");
            projected.align_text(" ", |w| w.mark_as_root(|w| w.write_doc(&guest)));
            projected.with_doc(|doc| doc.print(options))
        } else {
            guest.print(options)
        };
        let delimiter = self.delimiter(layout.info, maximum_run(&body, layout.info.marker));
        layout.write(
            writer,
            |writer| writer.text(delimiter),
            |writer| layout.write_printed_body(writer, &body),
        );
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
