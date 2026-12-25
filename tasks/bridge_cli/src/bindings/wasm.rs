use std::collections::BTreeSet;

use anyhow::{Result, bail, ensure};
use wasmparser::{BinaryReader, Encoding, Parser, Payload};

use super::descriptor::BridgeDescriptor;

const METADATA_SECTION: &str = "__wasm_bindgen_unstable";

pub(super) struct WasmMetadata<'a> {
    pub descriptors: Vec<BridgeDescriptor>,
    pub stripped: Vec<u8>,
    pub host_modules: BTreeSet<&'a str>,
}

pub(super) fn extract_metadata<'a>(
    bytes: &'a [u8],
    runtime_specifier: &str,
    is_host_module: impl Fn(&str) -> bool,
) -> Result<WasmMetadata<'a>> {
    let mut descriptors = Vec::new();
    let mut stripped = Vec::with_capacity(bytes.len());
    let mut retained_start = 0;
    let mut section_start = 8;
    let mut found_metadata = false;
    let mut host_modules = BTreeSet::new();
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
        } else if let Payload::ImportSection(reader) = payload {
            let content_start = usize::try_from(range.start)?;
            let mut rewritten = Vec::new();
            let mut cursor = content_start;
            for entry in reader.into_iter_with_offsets() {
                let (offset, group) = entry?;
                // Compact imports share one module name at the start of the group.
                let Some((_, import)) = group.into_iter().next().transpose()? else {
                    continue;
                };
                if !is_host_module(import.module) {
                    continue;
                }
                host_modules.insert(import.module);
                let start = usize::try_from(offset)?;
                let mut binary = BinaryReader::new(&bytes[start..section_end], offset);
                binary.read_string()?;
                rewritten.extend_from_slice(&bytes[cursor..start]);
                write_u32_leb128(&mut rewritten, u32::try_from(runtime_specifier.len())?);
                rewritten.extend_from_slice(runtime_specifier.as_bytes());
                cursor = usize::try_from(binary.original_position())?;
            }
            if !rewritten.is_empty() {
                rewritten.extend_from_slice(&bytes[cursor..section_end]);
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
    if !host_modules.is_empty() {
        ensure!(
            !has_start_section,
            "start section is not supported with JavaScript runtime imports"
        );
    }
    stripped.extend_from_slice(&bytes[retained_start..]);
    Ok(WasmMetadata {
        descriptors,
        stripped,
        host_modules,
    })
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

#[cfg(test)]
mod tests {
    use super::*;

    fn component(fields: &str) -> Vec<u8> {
        wat::parse_str(format!(
            r#"(module (@custom "{METADATA_SECTION}" "[]") {fields})"#
        ))
        .unwrap()
    }

    #[test]
    fn host_imports() {
        let imports = r#"(import "clock" "now" (func)) (import "other" "log" (func)) (import "clock" "tick" (func))"#;
        let bytes = component(imports);
        let metadata =
            extract_metadata(&bytes, "./runtime.mjs", |m| matches!(m, "clock" | "unused")).unwrap();
        assert_eq!(metadata.host_modules, BTreeSet::from(["clock"]));
        let expected = imports.replace("clock", "./runtime.mjs");
        assert_eq!(
            metadata.stripped,
            wat::parse_str(format!("(module {expected})")).unwrap()
        );

        let bytes = component(r#"(import "clock" "now" (func)) (func) (start 1)"#);
        assert!(extract_metadata(&bytes, "./runtime.mjs", |m| m == "clock").is_err());
        assert!(extract_metadata(&bytes, "./runtime.mjs", |_| false).is_ok());
    }
}
