use anyhow::{Result, bail, ensure};
use wasmparser::{BinaryReader, Encoding, Imports, Parser, Payload};

use super::descriptor::BridgeDescriptor;

const METADATA_SECTION: &str = "__wasm_bindgen_unstable";
const JS_PLUGIN_IMPORT_MODULE: &str = "swc_js_plugin";
const JS_PLUGIN_IMPORT_NAME: &str = "invoke_js_plugin";
const WASM_PLUGIN_JS_BACKEND_IMPORT_MODULE: &str = "swc_wasm_plugin_js_backend";

pub(super) struct WasmMetadata {
    pub descriptors: Vec<BridgeDescriptor>,
    pub stripped: Vec<u8>,
    pub has_js_plugin_import: bool,
    pub has_wasm_plugin_js_backend_import: bool,
}

pub(super) fn extract_metadata(bytes: &[u8], runtime_specifier: &str) -> Result<WasmMetadata> {
    let mut descriptors = Vec::new();
    let mut stripped = Vec::with_capacity(bytes.len());
    let mut retained_start = 0;
    let mut section_start = 8;
    let mut found_metadata = false;
    let mut has_js_plugin_import = false;
    let mut has_js_plugin_module_import = false;
    let mut has_wasm_plugin_js_backend_import = false;
    let mut has_start_section = false;

    for payload in Parser::new(0).parse_all(bytes) {
        let payload = payload?;
        if let Payload::Version { num, encoding, .. } = &payload
            && (*encoding != Encoding::Module || *num != 1)
        {
            bail!("expected a core WebAssembly module");
        }
        if matches!(&payload, Payload::StartSection { .. }) {
            has_start_section = true;
        }
        let Some((id, range)) = payload.as_section() else {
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
        } else if let Payload::ImportSection(reader) = &payload {
            for import in reader.clone().into_imports() {
                let import = import?;
                if import.module == JS_PLUGIN_IMPORT_MODULE {
                    has_js_plugin_module_import = true;
                }
                if import.module == WASM_PLUGIN_JS_BACKEND_IMPORT_MODULE {
                    has_wasm_plugin_js_backend_import = true;
                }
            }
            let content_start = usize::try_from(range.start)?;
            if let Some(rewritten) = rewrite_plugin_import_section(
                bytes,
                content_start,
                section_end,
                reader.clone(),
                runtime_specifier,
            )? {
                has_js_plugin_import = true;
                stripped.extend_from_slice(&bytes[retained_start..section_start]);
                stripped.push(id);
                write_u32_leb128(&mut stripped, u32::try_from(rewritten.len())?);
                stripped.extend_from_slice(&rewritten);
                retained_start = section_end;
            }
        }
        section_start = section_end;
    }

    ensure!(found_metadata, "missing bridge metadata");
    if has_wasm_plugin_js_backend_import || has_js_plugin_module_import {
        ensure!(
            !has_start_section,
            "start section is not supported with JavaScript runtime imports"
        );
    }
    stripped.extend_from_slice(&bytes[retained_start..]);
    Ok(WasmMetadata {
        descriptors,
        stripped,
        has_js_plugin_import,
        has_wasm_plugin_js_backend_import,
    })
}

fn rewrite_plugin_import_section(
    bytes: &[u8],
    content_start: usize,
    section_end: usize,
    reader: wasmparser::ImportSectionReader<'_>,
    runtime_specifier: &str,
) -> Result<Option<Vec<u8>>> {
    let mut replacements = Vec::new();
    for entry in reader {
        let Imports::Single(offset, import) = entry? else {
            continue;
        };
        if import.module != JS_PLUGIN_IMPORT_MODULE || import.name != JS_PLUGIN_IMPORT_NAME {
            continue;
        }
        let offset = usize::try_from(offset)?;
        let mut binary = BinaryReader::new(&bytes[offset..section_end], offset as u64);
        binary.read_string()?;
        let module_end = usize::try_from(binary.original_position())?;
        replacements.push((offset, module_end));
    }
    if replacements.is_empty() {
        return Ok(None);
    }
    let mut output = Vec::with_capacity(
        section_end - content_start + runtime_specifier.len() * replacements.len(),
    );
    let mut cursor = content_start;
    for (module_start, module_end) in replacements {
        output.extend_from_slice(&bytes[cursor..module_start]);
        write_u32_leb128(&mut output, u32::try_from(runtime_specifier.len())?);
        output.extend_from_slice(runtime_specifier.as_bytes());
        cursor = module_end;
    }
    output.extend_from_slice(&bytes[cursor..section_end]);
    Ok(Some(output))
}

fn write_u32_leb128(output: &mut Vec<u8>, mut value: u32) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        output.push(byte);
        if value == 0 {
            break;
        }
    }
}
