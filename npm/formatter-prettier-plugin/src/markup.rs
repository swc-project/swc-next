//! Native and Wasm markup document production.

use swc_next_bridge::bridge;
use swc_next_formatter::{
    BuiltinFormatters,
    bridge::FormatDocOutput,
    js::{FormatOptions, JsFormatterConfig},
    markup::{Dialect, HtmlWhitespaceSensitivity, MarkupDocumentProducer},
};
use swc_next_formatter_core::LabelId;
use swc_next_formatter_host::{EmbeddedOptions, FormatContext, FormatSession, FrontMatterSlot};

#[bridge(
    ts_args_type = "source: string, dialect: number, whitespace: number, indentBlocks: boolean, includeEmbeds: boolean, options: Uint8Array, template: boolean",
    ts_return_type = "Uint8Array"
)]
/// Produces a markup document.
pub fn format_markup_doc_buffer_sync(
    source: String,
    dialect: u32,
    whitespace: u32,
    indent_blocks: bool,
    include_embeds: bool,
    options: Option<JsFormatterConfig>,
    template: bool,
) -> Result<FormatDocOutput, String> {
    let input = markup_options(dialect, whitespace, indent_blocks, include_embeds, options)?;
    if template {
        let (writer, multiple) = MarkupDocumentProducer
            .write_template(input.context(), &source, input.host.markup)
            .map_err(|error| error.to_string())?;
        return writer
            .with_doc(|doc| doc.encode_with_label_data(&[[u8::from(multiple)]]))
            .map(FormatDocOutput::Document)
            .map_err(|error| error.to_string());
    }
    let mut slot = FrontMatterSlot::new(LabelId(0));
    let writer = MarkupDocumentProducer
        .write_with_front_matter(
            input.context(),
            &source,
            input.host.markup,
            include_embeds.then_some(&mut slot),
        )
        .map_err(|error| error.to_string())?;
    crate::encode_with_front_matter(&input.session, &source, writer, slot)
}

#[bridge(
    ts_args_type = "source: string, dialect: number, whitespace: number, indentBlocks: boolean, includeEmbeds: boolean, options: Uint8Array, start: number, end: number",
    ts_return_type = "Uint8Array"
)]
/// Produces a selected markup document with its actual UTF-16 bounds.
#[allow(clippy::too_many_arguments, reason = "Scalar native and Wasm ABI")]
pub fn format_markup_range_doc_buffer_sync(
    source: String,
    dialect: u32,
    whitespace: u32,
    indent_blocks: bool,
    include_embeds: bool,
    options: Option<JsFormatterConfig>,
    start: u32,
    end: u32,
) -> Result<FormatDocOutput, String> {
    let input = markup_options(dialect, whitespace, indent_blocks, include_embeds, options)?;
    crate::format_range(
        input.context(),
        &source,
        start..end,
        &MarkupDocumentProducer,
        &input.host.markup,
        // Markup recovers syntax errors. A failed guest service has no source diagnostic.
        |error| Err(error.to_string()),
    )
}

struct MarkupInput {
    session: FormatSession,
    host: BuiltinFormatters,
    embedded: EmbeddedOptions,
}

impl MarkupInput {
    fn context(&self) -> FormatContext<'_, '_> {
        self.session
            .context_with_dispatcher(&self.host, self.embedded)
    }
}

fn markup_options(
    dialect: u32,
    whitespace: u32,
    indent_blocks: bool,
    include_embeds: bool,
    options: Option<JsFormatterConfig>,
) -> Result<MarkupInput, String> {
    let dialect = match dialect {
        0 => Dialect::Html,
        1 => Dialect::Vue,
        2 => Dialect::Angular,
        3 => Dialect::Astro,
        4 => Dialect::Svelte,
        5 => Dialect::Xml,
        _ => return Err("invalid markup dialect".into()),
    };
    let html_whitespace_sensitivity = match whitespace {
        0 => HtmlWhitespaceSensitivity::Css,
        1 => HtmlWhitespaceSensitivity::Strict,
        2 => HtmlWhitespaceSensitivity::Ignore,
        _ => return Err("invalid HTML whitespace sensitivity".into()),
    };
    let js =
        FormatOptions::try_from(options.unwrap_or_default()).map_err(|error| error.to_string())?;
    let mut host = BuiltinFormatters::from(js);
    host.markup.dialect = dialect;
    host.markup.html_whitespace_sensitivity = html_whitespace_sensitivity;
    host.markup.vue_indent_script_and_style = indent_blocks;
    Ok(MarkupInput {
        session: FormatSession::new(js.into()),
        host,
        embedded: EmbeddedOptions {
            enabled: include_embeds,
            ..Default::default()
        },
    })
}
