//! Implementation behind `export_plugin!`. Each instance has one registered
//! layout. The path and overrides apply to the next format call only.

use std::mem;

use swc_next_formatter_host::protocol::decode_print_options;

use crate::{FormatSession, FormatterPlugin, PluginContext, PluginError, PrintOptions};

#[derive(Default)]
pub struct Guest {
    bytes: Vec<u8>,
    config: Option<(u32, PrintOptions)>,
    path: Option<String>,
    overrides: Vec<u8>,
}

impl Guest {
    pub fn reserve(&mut self, len: usize) -> *mut u8 {
        self.bytes.resize(len, 0);
        self.bytes.as_mut_ptr()
    }

    pub fn ptr(&self) -> *const u8 {
        self.bytes.as_ptr()
    }

    pub fn info<P: FormatterPlugin>(&mut self, _: &P) -> usize {
        self.bytes = serde_json::json!({
            "name": P::NAME,
            "fileExtensions": P::EXTENSIONS,
        })
        .to_string()
        .into_bytes();
        self.bytes.len()
    }

    pub fn register_config(&mut self, id: u32) {
        self.config = decode_print_options(&self.bytes).map(|layout| (id, layout));
    }

    pub fn set_override_config(&mut self) {
        self.overrides = mem::take(&mut self.bytes);
    }

    pub fn set_file_path(&mut self) {
        self.path = String::from_utf8(mem::take(&mut self.bytes)).ok();
    }

    pub fn format(&mut self, id: u32, plugin: &impl FormatterPlugin) -> usize {
        let path = self.path.take();
        let overrides = mem::take(&mut self.overrides);
        self.bytes = self
            .produce(id, plugin, path.as_deref(), &overrides)
            .unwrap_or_else(|error| error.encode());
        self.bytes.len()
    }

    fn produce(
        &self,
        id: u32,
        plugin: &impl FormatterPlugin,
        path: Option<&str>,
        overrides: &[u8],
    ) -> Result<Vec<u8>, PluginError> {
        let Some((_, layout)) = self.config.filter(|&(registered, _)| registered == id) else {
            return Err(PluginError::new(0..0, "invalid print configuration"));
        };
        let path = path.ok_or_else(|| PluginError::new(0..0, "missing or invalid file path"))?;
        let source = str::from_utf8(&self.bytes)
            .map_err(|_| PluginError::new(0..0, "invalid UTF-8 source"))?;
        let options = if overrides.is_empty() {
            Default::default()
        } else {
            plugin.decode_options(overrides)?
        };
        let session = FormatSession::new(layout);
        #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
        let context = session.context_with_dispatcher(&crate::host::Host, Default::default());
        #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
        let context = session.context();
        let doc = plugin.format(PluginContext::new(context, path), source, &options)?;
        Ok(doc.encode())
    }
}

#[cfg(test)]
mod tests;
