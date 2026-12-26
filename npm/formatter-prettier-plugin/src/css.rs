//! Native and Wasm stylesheet document production.

use swc_next_bridge::bridge;
use swc_next_formatter::{
    BuiltinFormatters,
    bridge::FormatDocOutput,
    css::{CssDocumentProducer, Dialect, Error, SyntaxOptions},
};
use swc_next_formatter_core::{IndentStyle, IndentWidth, PrintOptions};
use swc_next_formatter_host::FormatSession;

#[bridge(
    ts_args_type = "source: string, dialect: number, singleQuote: boolean, trailingCommas: boolean, lineWidth: number, indentWidth: number, useTabs: boolean, includeEmbeds: boolean, styleBlock: boolean",
    ts_return_type = "Uint8Array"
)]
/// Produces a stylesheet document.
#[allow(clippy::too_many_arguments, reason = "Scalar native and Wasm ABI")]
pub fn format_css_doc_buffer_sync(
    source: String,
    dialect: u32,
    single_quote: bool,
    trailing_commas: bool,
    line_width: u32,
    indent_width: u32,
    use_tabs: bool,
    include_embeds: bool,
    style_block: bool,
) -> Result<FormatDocOutput, String> {
    let (session, syntax) = css_options(
        dialect,
        single_quote,
        trailing_commas,
        line_width,
        indent_width,
        use_tabs,
    )?;
    let host = front_matter_host(&source, include_embeds, single_quote);
    let context = match &host {
        Some(host) => session.context_with_dispatcher(host, Default::default()),
        None => session.context(),
    };
    let result = if style_block {
        CssDocumentProducer.write_template(context, &source, syntax)
    } else {
        CssDocumentProducer.write(context, &source, syntax)
    };
    Ok(match result {
        Ok(writer) => FormatDocOutput::Document(writer.with_doc(|doc| doc.encode())),
        Err(error) => parse_error(error),
    })
}

#[bridge(
    ts_args_type = "source: string, dialect: number, singleQuote: boolean, trailingCommas: boolean, lineWidth: number, indentWidth: number, useTabs: boolean, includeEmbeds: boolean, start: number, end: number",
    ts_return_type = "Uint8Array"
)]
/// Produces a stylesheet selection with its actual UTF-16 bounds.
#[allow(clippy::too_many_arguments, reason = "Scalar native and Wasm ABI")]
pub fn format_css_range_doc_buffer_sync(
    source: String,
    dialect: u32,
    single_quote: bool,
    trailing_commas: bool,
    line_width: u32,
    indent_width: u32,
    use_tabs: bool,
    include_embeds: bool,
    start: u32,
    end: u32,
) -> Result<FormatDocOutput, String> {
    let (session, syntax) = css_options(
        dialect,
        single_quote,
        trailing_commas,
        line_width,
        indent_width,
        use_tabs,
    )?;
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
    if !enabled
        || !source
            .strip_prefix('\u{feff}')
            .unwrap_or(source)
            .starts_with("---")
    {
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
    line_width: u32,
    indent_width: u32,
    use_tabs: bool,
) -> Result<(FormatSession, SyntaxOptions), String> {
    let dialect = match dialect {
        0 => Dialect::Css,
        1 => Dialect::PostCss,
        2 => Dialect::Scss,
        3 => Dialect::Less,
        _ => return Err("invalid stylesheet dialect".into()),
    };
    let indent_width = u8::try_from(indent_width).map_err(|_| "invalid CSS indent width")?;
    let session = FormatSession::new(PrintOptions {
        line_width: u16::try_from(line_width).map_err(|_| "invalid CSS line width")?,
        indent_width: IndentWidth::try_from(indent_width).map_err(|error| error.to_string())?,
        indent_style: if use_tabs {
            IndentStyle::Tab
        } else {
            IndentStyle::Space
        },
        ..Default::default()
    });
    Ok((
        session,
        SyntaxOptions {
            dialect,
            single_quote,
            trailing_commas,
        },
    ))
}

fn parse_error(error: Error) -> FormatDocOutput {
    FormatDocOutput::Error {
        start: error.span.start,
        end: error.span.end,
        message: error.message.to_owned(),
    }
}
