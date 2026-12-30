//! Native and Wasm stylesheet document production.

use swc_next_bridge::bridge;
use swc_next_formatter::{
    BuiltinFormatters,
    bridge::FormatDocOutput,
    css::{CssDocumentProducer, Dialect, Error, SyntaxOptions},
};
use swc_next_formatter_core::LabelId;
use swc_next_formatter_host::{FormatSession, FrontMatter, FrontMatterSlot};

#[bridge(
    ts_args_type = "source: string, dialect: number, singleQuote: boolean, trailingCommas: boolean, includeEmbeds: boolean, styleBlock: boolean",
    ts_return_type = "Uint8Array"
)]
/// Produces a stylesheet document.
pub fn format_css_doc_buffer_sync(
    source: String,
    dialect: u32,
    single_quote: bool,
    trailing_commas: bool,
    include_embeds: bool,
    style_block: bool,
) -> Result<FormatDocOutput, String> {
    let syntax = css_options(dialect, single_quote, trailing_commas)?;
    let session = FormatSession::default();
    let mut slot = FrontMatterSlot::new(LabelId(0));
    let result = if style_block {
        CssDocumentProducer.write_template(session.context(), &source, syntax)
    } else {
        CssDocumentProducer.write_with_front_matter(
            session.context(),
            &source,
            syntax,
            include_embeds.then_some(&mut slot),
        )
    };
    match result {
        Ok(writer) => crate::embedded::encode_with_front_matter(&source, writer, slot),
        Err(error) => Ok(parse_error(error)),
    }
}

#[bridge(
    ts_args_type = "source: string, dialect: number, singleQuote: boolean, trailingCommas: boolean, includeEmbeds: boolean, start: number, end: number",
    ts_return_type = "Uint8Array"
)]
/// Produces a stylesheet selection with its actual UTF-16 bounds.
pub fn format_css_range_doc_buffer_sync(
    source: String,
    dialect: u32,
    single_quote: bool,
    trailing_commas: bool,
    include_embeds: bool,
    start: u32,
    end: u32,
) -> Result<FormatDocOutput, String> {
    let syntax = css_options(dialect, single_quote, trailing_commas)?;
    let session = FormatSession::default();
    let host = front_matter_host(&source, include_embeds, single_quote);
    let context = match &host {
        Some(host) => session.context_with_dispatcher(host, Default::default()),
        None => session.context(),
    };
    crate::format_range(
        context,
        &source,
        start..end,
        &CssDocumentProducer,
        &syntax,
        |error| Ok(parse_error(error)),
    )
}

fn front_matter_host(source: &str, enabled: bool, single_quote: bool) -> Option<BuiltinFormatters> {
    if !enabled || !FrontMatter::has_prefix(source.strip_prefix('\u{feff}').unwrap_or(source)) {
        return None;
    }
    let mut host = BuiltinFormatters::default();
    host.yaml.single_quote = single_quote;
    Some(host)
}

fn css_options(
    dialect: u32,
    single_quote: bool,
    trailing_commas: bool,
) -> Result<SyntaxOptions, String> {
    let dialect = match dialect {
        0 => Dialect::Css,
        1 => Dialect::PostCss,
        2 => Dialect::Scss,
        3 => Dialect::Less,
        _ => return Err("invalid stylesheet dialect".into()),
    };
    Ok(SyntaxOptions {
        dialect,
        single_quote,
        trailing_commas,
    })
}

fn parse_error(error: Error) -> FormatDocOutput {
    FormatDocOutput::Error {
        start: error.span.start,
        end: error.span.end,
        message: error.message.to_owned(),
    }
}
