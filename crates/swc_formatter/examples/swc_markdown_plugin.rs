//! Markdown delegates code fences and front matter through the SDK dispatcher.

#![cfg(all(target_arch = "wasm32", target_os = "unknown"))]

use swc_next_formatter_markdown::{MarkdownDocumentProducer, ProseWrap, SyntaxOptions};
use swc_next_formatter_plugin::prelude::*;

struct Markdown;

impl FormatterPlugin for Markdown {
    const NAME: &'static str = "swc-markdown";
    const EXTENSIONS: &'static [&'static str] = &[
        "md", "markdown", "mdown", "mdwn", "mkd", "mkdn", "mkdown", "ronn",
    ];
    type Options = SyntaxOptions;

    // Two bytes matching the Markdown bridge's proseWrap and singleQuote values.
    fn decode_options(&self, bytes: &[u8]) -> Result<SyntaxOptions, PluginError> {
        let &[wrap @ 0..=2, quote @ 0..=1] = bytes else {
            return Err(PluginError::new(0..0, "invalid Markdown options"));
        };
        Ok(SyntaxOptions {
            prose_wrap: [ProseWrap::Preserve, ProseWrap::Always, ProseWrap::Never]
                [usize::from(wrap)],
            single_quote: quote == 1,
        })
    }

    fn format<'a>(
        &self,
        ctx: PluginContext<'a, '_>,
        source: &'a str,
        options: &SyntaxOptions,
    ) -> Result<Doc<'a>, PluginError> {
        ctx.format
            .produce(&MarkdownDocumentProducer, source, options)
            .map_err(|error| PluginError::new(0..0, error.to_string()))
    }
}

export_plugin!(Markdown);
