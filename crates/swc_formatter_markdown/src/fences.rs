use std::borrow::Cow;

use crate::{
    blocks::Container,
    document::{Block, CodeBlock},
};
use swc_next_formatter_core::{LabelId, Writer};
use swc_next_formatter_host::{DispatchOutcome, EmbeddedError, InputKind};
use swc_next_markdown_parser::{
    CodeSource, Fence, SourceLine, extent, syntax::bullet_forms_thematic_break,
};

use crate::{BlankPrefix, DeferredBlock, EmbeddedBlock, FenceSlot, Formatter, Prefix, link_text};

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
    /// Empty source rows should stay empty even in multiline literals.
    TrimLiteral,
    /// Repeat the source indentation only if the guest preserves blank rows.
    Preserve,
}

/// The parent owns both the fence syntax and the lines around the guest.
#[derive(Clone, Copy)]
pub struct FenceLayout<'a> {
    info: FenceInfo<'a>,
    pub blank_lines: FenceBlankLines,
}

impl<'a> FenceLayout<'a> {
    /// Both delimiters use label 0. Label 1 holds the separator to append
    /// to the guest unless its last line already ends in a line break.
    pub fn write_template(self, writer: &mut Writer<'a>) {
        self.write(
            writer,
            |writer| writer.label(LabelId(0), |writer| writer.text(self.info.short())),
            |writer| writer.label(LabelId(1), |writer| writer.literal_line_with_indent()),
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
pub(super) enum LiteralLayout<'a> {
    Fence { footnote: &'a [SourceLine] },
    Verbatim(&'a [SourceLine]),
    Body,
}

// The guest consumes a whole document. Literal printing instead walks the
// projected lines directly, even in containers and with CRLF input.
fn fence_document<'a>(source: &'a str, block: &CodeBlock<Fence>) -> Cow<'a, str> {
    let code = block.original();
    let Some(edit) = &block.replacement else {
        return code.document(source);
    };
    let mut text = edit.clone();
    if code
        .lines
        .last()
        .is_some_and(|line| !line.ending().is_empty())
    {
        text.push('\n');
    }
    Cow::Owned(text)
}

#[derive(Clone)]
enum CodeLines<'a, 'b> {
    Source(&'a str, std::slice::Iter<'b, SourceLine>),
    Edited(std::str::Split<'a, char>),
}

impl<'a> Iterator for CodeLines<'a, '_> {
    type Item = (u8, &'a str);

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Source(source, lines) => {
                let line = lines.next()?;
                Some((
                    line.virtual_spaces,
                    swc_next_markdown_parser::span_text(source, line.content),
                ))
            }
            Self::Edited(lines) => Some((0, lines.next()?)),
        }
    }
}

impl<'a> Formatter<'a, '_, '_> {
    pub(super) fn fence(
        &mut self,
        block: &Block,
        code: &CodeBlock<Fence>,
        container: Container<'_>,
        writer: &mut Writer<'a>,
    ) -> Result<(), EmbeddedError> {
        let fence = &code.syntax;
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

        let rows = &code.original().lines;
        let footnote = if code.replacement.is_none() {
            container.footnote_rows(rows)
        } else {
            &[]
        };
        if language.is_empty() || (self.slots.is_none() && !self.context.embedding_enabled()) {
            self.source_fence(writer, info, code, footnote);
            return Ok(());
        }

        let Some(blank_lines) = self.fence_blank_lines(rows, footnote) else {
            self.source_fence(writer, info, code, footnote);
            return Ok(());
        };
        let body = fence_document(self.document.source, code);
        // With no code lines, the opening line break already puts the closing
        // delimiter on its own line. A single blank line has a nonempty LF.
        if body.is_empty() {
            self.source_fence(writer, info, code, footnote);
            return Ok(());
        }
        let layout = FenceLayout { info, blank_lines };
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
            writer.label(id, |writer| self.source_fence(writer, info, code, footnote));
            return Ok(());
        }

        match self.context.embed_code_fence(language, body)? {
            DispatchOutcome::Formatted(guest) => {
                let guest = guest.normalize_literal_lines();
                if blank_lines == FenceBlankLines::Preserve
                    && !guest
                        .matches_blank_lines(rows.iter().map(|line| line.raw_content().is_empty()))
                {
                    self.source_fence(writer, info, code, footnote);
                    return Ok(());
                }
                // The same delimiters must enclose every layout of the guest.
                let longest = guest.max_text_run(info.marker);
                // Shared fragments can describe much more text than the input.
                // Keep a pathological estimate from expanding the host syntax.
                if longest > self.text(block.span()).len().saturating_add(1024) {
                    self.source_fence(writer, info, code, footnote);
                    return Ok(());
                }
                let delimiter = self.delimiter(info, longest);
                layout.write(
                    writer,
                    |writer| writer.text(delimiter),
                    |writer| {
                        match layout.blank_lines {
                            FenceBlankLines::Trim | FenceBlankLines::TrimLiteral
                                if guest.is_empty() =>
                            {
                                writer.trim()
                            }
                            FenceBlankLines::TrimLiteral => {
                                writer.write_doc(&guest.trim_blank_indent())
                            }
                            FenceBlankLines::Preserve => {
                                writer.write_doc(&guest.preserve_blank_indent())
                            }
                            _ => writer.write_doc(&guest),
                        }
                        // Native producers leave the final separator to the host.
                        writer.literal_line_with_indent();
                    },
                );
            }
            DispatchOutcome::Fallback(_) => self.source_fence(writer, info, code, footnote),
        }
        Ok(())
    }

    fn fence_blank_lines(
        &self,
        rows: &[SourceLine],
        footnote: &[SourceLine],
    ) -> Option<FenceBlankLines> {
        // micromark accepts a blank continuation before consuming the four
        // spaces. Adding or removing them can change a multiline string.
        if footnote.is_empty() {
            return Some(if self.prefix_columns > 0 {
                FenceBlankLines::Trim
            } else {
                FenceBlankLines::Unindented
            });
        }
        let mut style = None;
        for (row, original) in rows.iter().zip(footnote) {
            if !self.text(row.content).trim_matches([' ', '\t']).is_empty() {
                continue;
            }
            // The guest would see only the excess columns of this blank row.
            if !row.raw_content().is_empty() {
                return None;
            }
            let blank = if original.raw_content().is_empty() {
                FenceBlankLines::TrimLiteral
            } else {
                FenceBlankLines::Preserve
            };
            if style.is_some_and(|previous| previous != blank) {
                // A guest may reorder lines, so keep mixed prefixes verbatim.
                return None;
            }
            style = Some(blank);
        }
        // A newly introduced blank line has no source indentation to copy.
        Some(style.unwrap_or(FenceBlankLines::TrimLiteral))
    }

    fn code_lines<'b, T: AsRef<CodeSource>>(&self, code: &'b CodeBlock<T>) -> CodeLines<'a, 'b> {
        let lines = &code.original().lines;
        match &code.replacement {
            // The AST may have a shorter lifetime than the resulting Doc.
            Some(edit) if !edit.is_empty() || !lines.is_empty() => {
                CodeLines::Edited(self.context.allocator().alloc_str(edit).split('\n'))
            }
            _ => CodeLines::Source(self.document.source, lines.iter()),
        }
    }

    pub(super) fn unlabelled_fence(&self, code: &CodeBlock<CodeSource>, writer: &mut Writer<'a>) {
        self.source_fence(writer, self.fence_info("", None), code, &[]);
    }

    fn source_fence<T: AsRef<CodeSource>>(
        &self,
        writer: &mut Writer<'a>,
        info: FenceInfo<'a>,
        code: &CodeBlock<T>,
        footnote: &[SourceLine],
    ) {
        let lines = self.code_lines(code);
        // Projected lines only remove source bytes or add spaces. When
        // the physical span contains no marker, no logical line can either.
        let rows = &code.original().lines;
        let longest = if let Some(edit) = &code.replacement {
            maximum_run(edit, info.marker)
        } else if rows.is_empty()
            || memchr::memchr(info.marker, self.text(extent(rows)).as_bytes()).is_none()
        {
            0
        } else {
            lines
                .clone()
                .map(|(_, text)| maximum_run(text, info.marker))
                .max()
                .unwrap_or(0)
        };
        let delimiter = self.delimiter(info, longest);
        info.write(
            writer,
            |writer| writer.text(delimiter),
            |writer| self.write_literal_lines(writer, lines, LiteralLayout::Fence { footnote }),
        );
    }

    pub(super) fn indented_code(
        &mut self,
        code: &CodeBlock<CodeSource>,
        bullet: Option<u8>,
        writer: &mut Writer<'a>,
    ) {
        // A literal code line cannot be escaped. Fence it if the bullet
        // and the first code line would form a thematic break.
        let lines = self.code_lines(code);
        if let Some(bullet) = bullet
            && let Some((_, first)) = lines.clone().next()
            && bullet_forms_thematic_break(bullet, first.as_bytes())
        {
            return self.unlabelled_fence(code, writer);
        }
        writer.text("    ");
        self.aligned(Prefix::Columns(4), writer, |formatter, writer| {
            formatter.write_literal_lines(writer, lines, LiteralLayout::Body);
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

    pub(super) fn write_literal_lines(
        &self,
        writer: &mut Writer<'a>,
        lines: impl Iterator<Item = (u8, &'a str)>,
        layout: LiteralLayout<'_>,
    ) {
        let fenced = matches!(layout, LiteralLayout::Fence { .. });
        let mut keep_indent = matches!(self.blank_prefix, BlankPrefix::QuotedFootnote);
        for (i, (spaces, text)) in lines.enumerate() {
            // With verbatim content, restoring a missing prefix can activate
            // syntax within the block, for example a description marker.
            if i != 0
                && let LiteralLayout::Verbatim(rows) = layout
                && rows[i].lazy
            {
                self.lazy_line(rows[i], writer);
                keep_indent = true;
                continue;
            }
            if fenced || i != 0 {
                line_after_literal(writer, keep_indent);
            }
            if spaces != 0 {
                // Four code columns and up to three columns left by a partial tab.
                writer.text(&"       "[..usize::from(spaces)]);
            }
            writer.text(text);
            keep_indent = spaces != 0
                || !text.is_empty()
                || match layout {
                    LiteralLayout::Fence { footnote } if i < footnote.len() => {
                        !footnote[i].raw_content().is_empty()
                    }
                    _ => matches!(self.blank_prefix, BlankPrefix::QuotedFootnote),
                };
        }
        if fenced {
            line_after_literal(writer, keep_indent);
        }
    }
}

fn line_after_literal(writer: &mut Writer<'_>, keep_indent: bool) {
    if keep_indent {
        writer.literal_line_with_indent();
    } else {
        writer.hard_line();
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
