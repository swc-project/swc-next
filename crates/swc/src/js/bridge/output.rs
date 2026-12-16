//! Binary transport of [`JsOutput`] for the source-to-source APIs.
//!
//! Output starts with code length, optional mappings length (`u32::MAX` means
//! absent), source map name count, source count (`u32::MAX` means the processed
//! source only), and diagnostic count, followed by UTF-8 code, mappings,
//! length-prefixed name strings, sources, and the parser bridge's packed
//! diagnostic records. Each source is a length-prefixed name, a content flag
//! byte, and a length-prefixed content when the flag is 1. When sources are
//! present, an ignore list count and the ignored source indexes follow them.

use swc_next_bridge::bridge;
#[cfg(not(target_family = "wasm"))]
use swc_next_bridge::{
    NativeAbi, create_buffer,
    napi::{
        self,
        bindgen_prelude::{Buffer, Either3},
    },
};
use swc_next_ecma_ast::ffi::ast as ast_ffi;

use super::Diagnostic;
use crate::js::JsOutput;

/// Source map v3 object.
#[bridge(object)]
pub struct SourceMap {
    pub version: u8,
    pub sources: Vec<String>,
    #[bridge(ts_type = "Array<string | null>")]
    pub sources_content: Vec<Option<String>>,
    pub names: Vec<String>,
    pub mappings: String,
    /// Indexes in `sources` of the sources that debuggers should ignore.
    pub ignore_list: Option<Vec<u32>>,
}

#[bridge(object, js_name = "JsOutput")]
pub struct OutputObject {
    pub code: String,
    /// Source map object. Absent when source maps are disabled.
    pub map: Option<SourceMap>,
    pub diagnostics: Vec<Diagnostic>,
}

fn write_bytes(bytes: &mut [u8], offset: &mut usize, data: &[u8]) {
    bytes[*offset..*offset + data.len()].copy_from_slice(data);
    *offset += data.len();
}

fn write_string(bytes: &mut [u8], offset: &mut usize, value: &str) {
    write_bytes(bytes, offset, &(value.len() as u32).to_le_bytes());
    write_bytes(bytes, offset, value.as_bytes());
}

/// Serialize into a buffer allocated after its exact size is known.
///
/// # Safety
/// `source` must be valid UTF-8 and `source_utf16_len` must match its UTF-16 length.
fn output_to_buffer<T: AsMut<[u8]>, E>(
    source: &str,
    source_utf16_len: u32,
    output: JsOutput,
    allocate: impl FnOnce(usize) -> Result<T, E>,
) -> Result<T, E> {
    let (mappings, names, sources): (&str, &[String], &[String]) = match &output.map {
        Some(map) => (&map.mappings, &map.names, &map.sources),
        None => ("", &[], &[]),
    };
    let sources_content = output.sources_content.as_deref();
    let names_size: usize = names.iter().map(|name| 4 + name.len()).sum();
    let sources_size: usize = sources_content.map_or(0, |contents| {
        sources
            .iter()
            .zip(contents)
            .map(|(source, content)| 5 + source.len() + content.as_ref().map_or(0, |c| 4 + c.len()))
            .sum::<usize>()
            + 4
            + 4 * output.ignore_list.len()
    });
    let size = 20
        + output.code.len()
        + mappings.len()
        + names_size
        + sources_size
        + ast_ffi::diagnostics_buffer_size(&output.diagnostics);
    let mut buffer = allocate(size)?;
    let bytes = buffer.as_mut();
    let header = [
        output.code.len() as u32,
        output
            .map
            .as_ref()
            .map_or(u32::MAX, |map| map.mappings.len() as u32),
        names.len() as u32,
        sources_content.map_or(u32::MAX, |_| sources.len() as u32),
        output.diagnostics.len() as u32,
    ];
    for (word, bytes) in header.into_iter().zip(bytes[..20].as_chunks_mut::<4>().0) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    let mut offset = 20;
    write_bytes(bytes, &mut offset, output.code.as_bytes());
    write_bytes(bytes, &mut offset, mappings.as_bytes());
    for name in names {
        write_string(bytes, &mut offset, name);
    }
    if let Some(contents) = sources_content {
        for (source, content) in sources.iter().zip(contents) {
            write_string(bytes, &mut offset, source);
            match content {
                Some(content) => {
                    write_bytes(bytes, &mut offset, &[1]);
                    write_string(bytes, &mut offset, content);
                }
                None => write_bytes(bytes, &mut offset, &[0]),
            }
        }
        write_bytes(
            bytes,
            &mut offset,
            &(output.ignore_list.len() as u32).to_le_bytes(),
        );
        for index in &output.ignore_list {
            write_bytes(bytes, &mut offset, &index.to_le_bytes());
        }
    }
    ast_ffi::serialize_diagnostics(
        source,
        &output.diagnostics,
        &mut bytes[offset..],
        source_utf16_len as usize,
    );
    Ok(buffer)
}

/// Serialize the output into an owned buffer.
///
/// `source` must be the processed source, and `source_utf16_len` must match
/// its UTF-16 length.
pub fn output_to_vec(source: &str, source_utf16_len: u32, output: JsOutput) -> Vec<u8> {
    let Ok(buffer) = output_to_buffer(source, source_utf16_len, output, |size| {
        Ok::<_, std::convert::Infallible>(vec![0; size])
    });
    buffer
}

/// Native Node.js return value for [`output_to_node`].
#[cfg(not(target_family = "wasm"))]
pub type NodeJsOutput = Either3<
    <String as NativeAbi>::Abi,
    (
        <String as NativeAbi>::Abi,
        <String as NativeAbi>::Abi,
        Vec<<String as NativeAbi>::Abi>,
    ),
    Buffer,
>;

/// Return code (and raw source map mappings/names) through the native string bridge
/// when no diagnostics are present and the map points to the processed source.
/// Otherwise serialize into a Node-owned buffer.
///
/// `source` must be the processed source, and `source_utf16_len` must match
/// its UTF-16 length.
#[cfg(not(target_family = "wasm"))]
pub fn output_to_node(
    env: &napi::Env,
    source: &str,
    source_utf16_len: u32,
    output: JsOutput,
) -> napi::Result<NodeJsOutput> {
    if output.diagnostics.is_empty() && output.sources_content.is_none() {
        return match output.map {
            None => Ok(Either3::A(String::into_native(output.code))),
            Some(map) => Ok(Either3::B((
                String::into_native(output.code),
                String::into_native(map.mappings),
                map.names.into_iter().map(String::into_native).collect(),
            ))),
        };
    }
    output_to_buffer(source, source_utf16_len, output, |size| {
        create_buffer(env, size)
    })
    .map(Either3::C)
}
