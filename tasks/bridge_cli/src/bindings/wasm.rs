use anyhow::{Context, Result, bail, ensure};
use wasm_bindgen_cli_support::Bindgen;
use wasmparser::{Encoding, Parser, Payload};

use super::descriptor::BridgeDescriptor;

const METADATA_SECTION: &str = "__swc_bridge_metadata";

pub(super) fn generate_host_bindings(name: &str, bytes: Vec<u8>) -> Result<(Vec<u8>, String)> {
    let mut has_bindgen_metadata = false;
    for payload in Parser::new(0).parse_all(&bytes) {
        if let Payload::CustomSection(section) = payload?
            && section.name() == "__wasm_bindgen_unstable"
        {
            has_bindgen_metadata = true;
            break;
        }
    }
    if !has_bindgen_metadata {
        return Ok((bytes, "export {};\n".into()));
    }

    // Generate the dependency's host glue without replacing SWC's bridge ABI.
    let mut generated = Bindgen::new()
        .input_bytes(name, bytes)
        .bundler(true)?
        .keep_lld_exports(true)
        .typescript(false)
        .generate_output()
        .context("failed to generate Wasm host bindings")?;
    ensure!(
        generated.snippets().values().all(Vec::is_empty)
            && generated.local_modules().is_empty()
            && generated.npm_dependencies().is_empty(),
        "Wasm host bindings must be self-contained"
    );
    let host = generated.js().to_owned();
    let wasm = generated.wasm_mut();
    let original_module = format!("./{name}_bg.js");
    let host_module = format!("./{name}.host.mjs");
    for import in wasm.imports.iter_mut() {
        ensure!(
            import.module == original_module,
            "unsupported Wasm host import: {}.{}",
            import.module,
            import.name
        );
        import.module.clone_from(&host_module);
    }
    Ok((wasm.emit_wasm(), host))
}

pub(super) fn extract_metadata(bytes: &[u8]) -> Result<(Vec<BridgeDescriptor>, Vec<u8>)> {
    let mut descriptors = Vec::new();
    let mut stripped = Vec::with_capacity(bytes.len());
    let mut retained_start = 0;
    let mut section_start = 8;
    let mut found_metadata = false;

    for payload in Parser::new(0).parse_all(bytes) {
        let payload = payload?;
        if let Payload::Version { num, encoding, .. } = &payload
            && (*encoding != Encoding::Module || *num != 1)
        {
            bail!("expected a core WebAssembly module");
        }
        let Some((_, range)) = payload.as_section() else {
            continue;
        };
        let section_end = usize::try_from(range.end)?;
        if let Payload::CustomSection(section) = &payload
            && section.name() == METADATA_SECTION
        {
            found_metadata = true;
            // The linker concatenates the JSON arrays emitted by individual items.
            for item in serde_json::Deserializer::from_slice(section.data())
                .into_iter::<Vec<BridgeDescriptor>>()
            {
                descriptors.extend(item?);
            }
            // Preserve all other sections byte-for-byte, including their headers.
            stripped.extend_from_slice(&bytes[retained_start..section_start]);
            retained_start = section_end;
        }
        section_start = section_end;
    }

    ensure!(found_metadata, "missing bridge metadata");
    stripped.extend_from_slice(&bytes[retained_start..]);
    Ok((descriptors, stripped))
}
