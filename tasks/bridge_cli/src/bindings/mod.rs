mod descriptor;
mod environment;
mod render;
mod wasm;

use std::{fs, path::Path};

use anyhow::Result;

pub(super) fn generate(input: &Path, output_dir: &Path, name: &str, version: &str) -> Result<()> {
    let bytes = fs::read(input)?;
    let runtime_name = format!("{name}.runtime.mjs");
    let runtime_specifier = format!("./{runtime_name}");
    let metadata = wasm::extract_metadata(&bytes, &runtime_specifier)?;
    let binding = render::render_binding(
        metadata.descriptors,
        &runtime_name,
        metadata.has_js_plugin_import,
    )?;

    fs::create_dir_all(output_dir)?;
    for (name, content) in [
        (format!("{name}.bridge.mjs"), binding.as_bytes()),
        (runtime_name, include_bytes!("runtime.mjs").as_slice()),
        (format!("{name}.wasm"), metadata.stripped.as_slice()),
    ] {
        let output = output_dir.join(name);
        fs::write(&output, content)?;
    }
    environment::write_entries(
        output_dir,
        name,
        version,
        metadata.has_wasm_plugin_js_backend_import,
    )
}
