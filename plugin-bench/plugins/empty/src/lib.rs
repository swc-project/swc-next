use swc_next_plugin::{PluginContext, TransformPlugin};

struct EmptyPlugin;

impl TransformPlugin for EmptyPlugin {
    fn transform(&self, _ctx: &mut PluginContext<'_>) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(not(target_family = "wasm"))]
swc_next_plugin::export_native_plugin!(EmptyPlugin);

#[cfg(target_family = "wasm")]
swc_next_plugin::export_wasm_plugin!(EmptyPlugin);
