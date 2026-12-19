//! Native and Wasm Markdown formatting document production.
//!
//! Experimental and unstable. APIs, document formats, and formatting output may
//! change without notice.

use swc_next_bridge::bridge;
use swc_next_formatter::{
    BuiltinFormatters,
    bridge::{utf8_range, utf16_range_record},
};
use swc_next_formatter_core::{IndentStyle, IndentWidth, LineEnding, PrintOptions, Writer};
use swc_next_formatter_host::FormatSession;
use swc_next_formatter_markdown::{
    Dialect, EmbeddedBlock, MarkdownDocumentProducer, ProseWrap, SyntaxOptions, ast_range_to_doc,
    bridge::{DeferredBlock, FenceBlankLines, deferred_document, deferred_range_document},
};

#[bridge(
    ts_args_type = "source: string, proseWrap: number, singleQuote: boolean, lineWidth: number, indentWidth: number, useTabs: boolean, lineEnding: number, includeEmbeds: boolean, mdx: boolean",
    ts_return_type = "Uint8Array"
)]
/// Produces a SWCD document with optional records for deferred Markdown blocks.
#[allow(
    clippy::too_many_arguments,
    reason = "The binding passes scalar options across the native and Wasm ABIs."
)]
pub fn format_markdown_doc_buffer_sync(
    source: String,
    prose_wrap: u32,
    single_quote: bool,
    line_width: u32,
    indent_width: u32,
    use_tabs: bool,
    line_ending: u32,
    include_embeds: bool,
    mdx: bool,
) -> Result<Vec<u8>, String> {
    let (layout, options) = markdown_options(
        mdx,
        prose_wrap,
        single_quote,
        line_width,
        indent_width,
        use_tabs,
        line_ending,
    )?;
    let session = FormatSession::new(layout);
    let context = session.context();
    if !include_embeds {
        let doc = context
            .produce(&MarkdownDocumentProducer, &source, &options)
            .map_err(|error| error.to_string())?;
        return Ok(doc.encode());
    }
    u32::try_from(source.len()).map_err(|_| "Markdown source exceeds u32::MAX bytes")?;
    let (doc, blocks) = deferred_document(&options.parse(&source), context, options)
        .map_err(|error| error.to_string())?;
    let records = blocks
        .into_iter()
        .map(|block| encode_block(block, &session))
        .collect::<Result<Vec<_>, _>>()?;
    doc.encode_with_label_data(&records)
        .map_err(|error| error.to_string())
}

#[bridge(
    ts_args_type = "source: string, proseWrap: number, singleQuote: boolean, lineWidth: number, indentWidth: number, useTabs: boolean, lineEnding: number, includeEmbeds: boolean, mdx: boolean, start: number, end: number, deferEmbeds: boolean",
    ts_return_type = "Uint8Array"
)]
/// Produces a selected Markdown Doc with any deferred block records followed by its actual UTF-16 bounds.
#[allow(
    clippy::too_many_arguments,
    reason = "The binding passes scalar options across the native and Wasm ABIs."
)]
pub fn format_markdown_range_doc_buffer_sync(
    source: String,
    prose_wrap: u32,
    single_quote: bool,
    line_width: u32,
    indent_width: u32,
    use_tabs: bool,
    line_ending: u32,
    include_embeds: bool,
    mdx: bool,
    start: u32,
    end: u32,
    defer_embeds: bool,
) -> Result<Vec<u8>, String> {
    let (layout, options) = markdown_options(
        mdx,
        prose_wrap,
        single_quote,
        line_width,
        indent_width,
        use_tabs,
        line_ending,
    )?;
    let session = FormatSession::new(layout);
    let requested = utf8_range(&source, start..end)?;
    let ast = options.parse(&source);
    let builtin = BuiltinFormatters::for_markdown(options);
    let selected = if include_embeds && defer_embeds {
        deferred_range_document(&ast, requested, session.context(), options)
    } else {
        let context = if include_embeds {
            session.context_with_dispatcher(&builtin, Default::default())
        } else {
            session.context()
        };
        ast_range_to_doc(&ast, requested, context, options)
            .map(|selected| selected.map(|doc| (doc, Vec::new())))
    }
    .map_err(|error| error.to_string())?;
    let Some((selected, blocks)) = selected else {
        return Ok(Writer::new(session.allocator()).finish().encode());
    };
    let mut records = blocks
        .into_iter()
        .map(|block| encode_block(block, &session))
        .collect::<Result<Vec<_>, _>>()?;
    records.push(utf16_range_record(&source, selected.source_range()).to_vec());
    selected
        .into_document()
        .encode_with_label_data(&records)
        .map_err(|error| error.to_string())
}

fn markdown_options(
    mdx: bool,
    prose_wrap: u32,
    single_quote: bool,
    line_width: u32,
    indent_width: u32,
    use_tabs: bool,
    line_ending: u32,
) -> Result<(PrintOptions, SyntaxOptions), String> {
    let prose_wrap = match prose_wrap {
        0 => ProseWrap::Preserve,
        1 => ProseWrap::Always,
        2 => ProseWrap::Never,
        _ => return Err("invalid Markdown prose wrap option".into()),
    };
    let options = SyntaxOptions {
        dialect: if mdx { Dialect::Mdx } else { Dialect::Markdown },
        prose_wrap,
        single_quote,
    };
    let line_ending = match line_ending {
        0 => LineEnding::Lf,
        1 => LineEnding::CrLf,
        2 => LineEnding::Cr,
        _ => return Err("invalid Markdown line ending".into()),
    };
    let indent_width = u8::try_from(indent_width).map_err(|_| "invalid Markdown indent width")?;
    let layout = PrintOptions {
        line_width: u16::try_from(line_width).map_err(|_| "invalid Markdown line width")?,
        indent_width: IndentWidth::try_from(indent_width).map_err(|error| error.to_string())?,
        indent_style: if use_tabs {
            IndentStyle::Tab
        } else {
            IndentStyle::Space
        },
        line_ending,
    };
    Ok((layout, options))
}

fn encode_block<'a>(
    request: DeferredBlock<'a>,
    session: &'a FormatSession,
) -> Result<Vec<u8>, String> {
    let mut record = match request.block {
        EmbeddedBlock::Mdx {
            start,
            end,
            language,
            body,
            body_width,
        } => {
            let mut record = block_record(2, start, end, &[language, &body])?;
            record.extend(u32::from(body_width).to_le_bytes());
            Ok(record)
        }
        EmbeddedBlock::Fence(fence) => block_record(
            0,
            fence.start,
            fence.end,
            &[
                &fence.language,
                &fence.body,
                fence.meta.as_deref().unwrap_or(""),
                fence.source_info.as_deref().unwrap_or(""),
            ],
        ),
        EmbeddedBlock::FrontMatter {
            start,
            end,
            language,
            opening,
            closing,
            body,
        } => block_record(1, start, end, &[&language, &body, &opening, &closing]),
    }?;
    if let Some(layout) = request.fence {
        record.extend(u32::from(layout.body_width).to_le_bytes());
        let blank_lines: u32 = match layout.blank_lines {
            FenceBlankLines::Unindented => 0,
            FenceBlankLines::Trim => 1,
            FenceBlankLines::Preserve => 2,
        };
        record.extend(blank_lines.to_le_bytes());
        // Keep the template's label namespace independent of the outer Doc.
        let mut template = Writer::new(session.allocator());
        layout.write_template(&mut template);
        let bytes = template.finish().encode();
        write_word(&mut record, bytes.len())?;
        record.extend(bytes);
    }
    Ok(record)
}

fn block_record(kind: u32, start: u32, end: u32, fields: &[&str]) -> Result<Vec<u8>, String> {
    let mut record = Vec::new();
    record.extend(kind.to_le_bytes());
    record.extend(start.to_le_bytes());
    record.extend(end.to_le_bytes());
    for field in fields {
        write_text(&mut record, field)?;
    }
    Ok(record)
}

fn write_text(output: &mut Vec<u8>, text: &str) -> Result<(), String> {
    write_word(output, text.len())?;
    output.extend_from_slice(text.as_bytes());
    Ok(())
}

fn write_word(output: &mut Vec<u8>, value: usize) -> Result<(), String> {
    let value = u32::try_from(value).map_err(|_| "Markdown document exceeds bridge size limit")?;
    output.extend(value.to_le_bytes());
    Ok(())
}
