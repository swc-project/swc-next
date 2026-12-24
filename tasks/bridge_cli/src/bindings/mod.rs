mod descriptor;
mod environment;
mod render;
mod wasm;

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};

use self::descriptor::BridgeDescriptor;

pub(super) fn generate(
    input: &Path,
    output_dir: &Path,
    name: &str,
    version: &str,
    bindings: &BTreeMap<String, PathBuf>,
    import_sources: &BTreeMap<String, Vec<PathBuf>>,
) -> Result<()> {
    let bytes = fs::read(input)?;
    let runtime_name = format!("{name}.runtime.mjs");
    let runtime_specifier = format!("./{runtime_name}");
    let mut metadata = wasm::extract_metadata(&bytes, &runtime_specifier, |module| {
        import_sources.contains_key(module)
    })?;
    let mut runtime = String::from(include_str!("runtime.mjs"));
    let mut included = BTreeSet::new();
    let has_js_plugin_import = metadata.host_modules.contains("swc_js_plugin");
    let sources = metadata
        .host_modules
        .into_iter()
        .flat_map(|module| &import_sources[module])
        .chain(bindings.values());
    for path in sources {
        let canonical = path
            .canonicalize()
            .with_context(|| path.display().to_string())?;
        if included.insert(canonical) {
            append_source(&mut runtime, path)?;
        }
    }

    // A handwritten binding replaces its generated wrapper at every package entry.
    for name in bindings.keys() {
        let index = metadata
            .descriptors
            .iter()
            .position(|descriptor| {
                matches!(descriptor, BridgeDescriptor::Function(function) if &function.js_name == name)
            })
            .with_context(|| format!("no bridge export named {name}"))?;
        metadata.descriptors.swap_remove(index);
    }
    let mut binding = if !bindings.is_empty()
        && !metadata
            .descriptors
            .iter()
            .any(|d| matches!(d, BridgeDescriptor::Function(_)))
    {
        String::new()
    } else {
        render::render_binding(metadata.descriptors, &runtime_name, has_js_plugin_import)?
    };
    for name in bindings.keys() {
        writeln!(
            binding,
            "export {{ {name} }} from {};",
            serde_json::to_string(&runtime_specifier)?
        )?;
    }

    fs::create_dir_all(output_dir)?;
    for (name, content) in [
        (format!("{name}.bridge.mjs"), binding.as_bytes()),
        (runtime_name, runtime.as_bytes()),
        (format!("{name}.wasm"), metadata.stripped.as_slice()),
    ] {
        let output = output_dir.join(name);
        fs::write(&output, content)?;
    }
    environment::write_entries(output_dir, name, version)
}

fn append_source(runtime: &mut String, path: &Path) -> Result<()> {
    runtime.push('\n');
    runtime.push_str(
        &fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?,
    );
    Ok(())
}
