//! JS/TS document producer with the same binary syntax options as the JS bridge.

#![cfg(all(target_arch = "wasm32", target_os = "unknown"))]

use swc_next_bridge::BridgeDecodeOptional;
use swc_next_ecma_ast::SourceType;
use swc_next_ecma_parser::Options;
use swc_next_formatter::js::{
    FormatOptions, JsFormatterConfig, bridge::source_diagnostic, parser_options_from_path,
};
use swc_next_formatter_js::{EcmaDocumentProducer, SyntaxOptions};
use swc_next_formatter_plugin::prelude::*;

struct JavaScript;

impl FormatterPlugin for JavaScript {
    const NAME: &'static str = "swc-javascript";
    const EXTENSIONS: &'static [&'static str] =
        &["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"];
    type Options = SyntaxOptions;

    fn decode_options(&self, bytes: &[u8]) -> Result<SyntaxOptions, PluginError> {
        let config = JsFormatterConfig::decode_optional(bytes.to_vec())
            .flatten()
            .ok_or_else(|| PluginError::new(0..0, "invalid JavaScript options"))?;
        FormatOptions::try_from(config)
            .map(Into::into)
            .map_err(|error| PluginError::new(0..0, error.to_string()))
    }

    fn format<'a>(
        &self,
        ctx: PluginContext<'a, '_>,
        source: &'a str,
        options: &SyntaxOptions,
    ) -> Result<Doc<'a>, PluginError> {
        // An explicit binding may use a custom extension for plain JavaScript.
        let parser = parser_options_from_path(ctx.path).unwrap_or(Options {
            source_type: SourceType::Unambiguous,
            ..Default::default()
        });
        let producer = EcmaDocumentProducer::new(parser);
        ctx.format
            .produce(&producer, source, options)
            .map_err(|error| {
                source_diagnostic(error).unwrap_or_else(|message| PluginError::new(0..0, message))
            })
    }
}

export_plugin!(JavaScript);
