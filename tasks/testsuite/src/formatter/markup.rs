//! Compare native markup output with Prettier's document and range snapshots and plugin fixtures.
use super::{
    OptionSet,
    options::format_options,
    range::{FixtureRange, format_selection},
    snapshot::{Scope, run_snapshots},
};
use swc_next_formatter::{
    BuiltinFormatters,
    markup::{self, Dialect, FormatOptions, HtmlWhitespaceSensitivity},
};
use swc_next_formatter_core::{Doc, Writer};
use swc_next_formatter_host::{
    DispatchOutcome, DispatchResult, EmbeddedDispatcher, FormatContext, TemplateDocument,
    TemplateRequest, TextRequest,
};

mod plugin;

pub fn run_markup_conformance(language: &str) -> Result<Option<String>, String> {
    let dialect = match language {
        "html" => Dialect::Html,
        "vue" => Dialect::Vue,
        "angular" => Dialect::Angular,
        _ => return plugin::run(language),
    };
    run_snapshots(language, Scope::DocumentsAndRanges, |source, options| {
        configure(dialect, source, options)
    })
}

fn configure(
    dialect: Dialect,
    source: &str,
    options: &mut OptionSet,
) -> Result<impl Fn(&str) -> Result<String, markup::FormatRangeError> + use<>, String> {
    let range = FixtureRange::take(options)?.byte_range(source)?;
    let vue_indent_script_and_style = options
        .remove("vueIndentScriptAndStyle")
        .is_some_and(|v| v == true);
    let common = format_options(options, source)?;
    let html_whitespace_sensitivity = match options
        .get("htmlWhitespaceSensitivity")
        .and_then(|v| v.as_str())
    {
        Some("strict") => HtmlWhitespaceSensitivity::Strict,
        Some("ignore") => HtmlWhitespaceSensitivity::Ignore,
        _ => HtmlWhitespaceSensitivity::Css,
    };
    let mut guests = BuiltinFormatters::from(common.js);
    guests.markup.dialect = dialect;
    guests.markup.html_whitespace_sensitivity = html_whitespace_sensitivity;
    guests.markup.vue_indent_script_and_style = vue_indent_script_and_style;
    let options = FormatOptions {
        layout: common.js.into(),
        syntax: guests.markup,
        embedded: swc_next_formatter_host::EmbeddedOptions {
            enabled: common.embeds,
            ..Default::default()
        },
    };
    let guests = FixturePlugins(guests);
    Ok(move |input: &str| {
        format_selection(
            input,
            range,
            || markup::format_with_dispatcher(input, options, &guests),
            |range| markup::format_range_with_dispatcher(input, range, options, &guests),
        )
    })
}

// Vue's with-plugins suite supplies a toy language through Prettier's
// plugin API. Supply the equivalent guest only in the conformance host.
struct FixturePlugins(BuiltinFormatters);

impl EmbeddedDispatcher for FixturePlugins {
    fn dispatch_text<'a>(
        &self,
        context: FormatContext<'a, '_>,
        request: TextRequest<'a, '_>,
    ) -> DispatchResult<Doc<'a>> {
        if request.language != "uppercase-rocks" || self.0.markup.dialect != Dialect::Vue {
            return self.0.dispatch_text(context, request);
        }
        let source = request.source.strip_prefix('\n').unwrap_or(request.source);
        let mut writer = Writer::new(context.allocator());
        writer.literal_text(source.trim_end_matches(['\r', '\n']).to_uppercase());
        Ok(DispatchOutcome::Formatted(writer.finish()))
    }

    fn dispatch_template<'a>(
        &self,
        context: FormatContext<'a, '_>,
        request: TemplateRequest<'a, '_>,
    ) -> DispatchResult<TemplateDocument<'a>> {
        self.0.dispatch_template(context, request)
    }
}
