//! Route stdin and embedded documents to local Wasm plugins.

#[cfg(target_family = "wasm")]
fn main() {
    eprintln!("The wasm_format example requires a native host.");
}

#[cfg(not(target_family = "wasm"))]
use native::main;

#[cfg(not(target_family = "wasm"))]
mod native {
    use std::{collections::HashMap, error::Error, fs, io, path::Path, rc::Rc};

    use clap::Parser;
    use swc_next_formatter::{
        BuiltinFormatters, markdown::MarkdownDocumentProducer, wasm::WasmPlugin,
    };
    use swc_next_formatter_core::{Doc, PrintOptions};
    use swc_next_formatter_host::{
        DispatchResult, EmbeddedDispatcher, FormatContext, FormatSession, InputKind, TextRequest,
    };

    #[derive(Parser)]
    struct Args {
        /// Virtual filename for stdin. Markdown can be handled by the native formatter.
        filename: String,
        /// Use the module's file associations or select one extension explicitly.
        /// Later routes replace earlier matches for the same key.
        #[arg(long, value_name = "[LANG=]PATH", required = true)]
        plugin: Vec<String>,
        #[arg(long, default_value_t = 80)]
        width: u16,
    }

    #[derive(Default)]
    struct Plugins {
        extensions: HashMap<String, Rc<WasmPlugin>>,
        file_names: HashMap<String, Rc<WasmPlugin>>,
    }

    impl Plugins {
        fn load(&mut self, route: &str) -> Result<(), Box<dyn Error + Send + Sync>> {
            if let Some((language, path)) = route.split_once('=') {
                let plugin = WasmPlugin::new(&fs::read(path)?)?;
                self.extensions
                    .insert(language.to_ascii_lowercase(), Rc::new(plugin));
                return Ok(());
            }
            let plugin = Rc::new(WasmPlugin::new(&fs::read(route)?)?);
            let info = plugin.info()?;
            for extension in info.file_extensions {
                self.extensions
                    .insert(extension.to_ascii_lowercase(), Rc::clone(&plugin));
            }
            for name in info.file_names {
                self.file_names.insert(name, Rc::clone(&plugin));
            }
            Ok(())
        }
    }

    impl EmbeddedDispatcher for Plugins {
        fn dispatch_text<'a>(
            &self,
            context: FormatContext<'a, '_>,
            request: TextRequest<'a, '_>,
        ) -> DispatchResult<Doc<'a>> {
            if context.input_kind() == InputKind::Document
                && let Some(plugin) = self.extensions.get(&request.language.to_ascii_lowercase())
            {
                let path = format!("embedded.{}", request.language);
                return Ok(plugin.produce_embedded(context, request.source, &path));
            }
            BuiltinFormatters::default().dispatch_text(context, request)
        }
    }

    pub(super) fn main() -> Result<(), Box<dyn Error + Send + Sync>> {
        let args = Args::parse();
        let mut plugins = Plugins::default();
        for route in args.plugin {
            plugins.load(&route)?;
        }
        let layout = PrintOptions {
            line_width: args.width,
            ..Default::default()
        };
        let input = io::read_to_string(io::stdin())?;
        let output = format(&plugins, &args.filename, &input, layout)?;
        print!("{output}");
        Ok(())
    }

    fn format(
        plugins: &Plugins,
        filename: &str,
        source: &str,
        layout: PrintOptions,
    ) -> Result<String, Box<dyn Error + Send + Sync>> {
        let path = Path::new(filename);
        let language = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let plugin = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| plugins.file_names.get(name))
            .or_else(|| plugins.extensions.get(&language));
        let session = FormatSession::new(layout);
        let context = session.context_with_dispatcher(plugins, Default::default());
        // Parsers recognize the file BOM themselves. A second U+FEFF is content.
        let doc = match plugin {
            Some(plugin) => context.produce(plugin.as_ref(), source, filename)?,
            None if matches!(language.as_str(), "md" | "markdown") => {
                context.produce(&MarkdownDocumentProducer, source, &Default::default())?
            }
            None => return Err(format!("no plugin for {filename}").into()),
        };
        let mut output = doc.print(layout);
        if source.starts_with('\u{feff}') && !output.starts_with('\u{feff}') {
            output.insert(0, '\u{feff}');
        }
        Ok(output)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn markdown_bom() {
            let plugins = Plugins::default();
            let layout = PrintOptions::default();

            let source = "\u{feff}#   Title\n";
            let output = format(&plugins, "input.md", source, layout).unwrap();
            assert_eq!(output, "\u{feff}# Title\n");

            let source = "\u{feff}\u{feff}#   Title\n";
            let output = format(&plugins, "input.md", source, layout).unwrap();
            assert_eq!(output, "\u{feff}\n\u{feff}# Title\n");
        }
    }
}
