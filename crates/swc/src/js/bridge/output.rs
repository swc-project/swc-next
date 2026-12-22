//! Binary transport of [`JsOutput`] for the source-to-source APIs.
//!
//! Output starts with code length, optional mappings length (`u32::MAX` means
//! absent), source map name count, and diagnostic count, followed by UTF-8
//! code, mappings, length-prefixed name strings, and the parser bridge's
//! packed diagnostic records.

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

use crate::js::JsOutput;

/// Source map v3 object.
#[bridge(object)]
pub struct SourceMap {
    pub version: u8,
    pub sources: Vec<String>,
    pub sources_content: Vec<String>,
    pub names: Vec<String>,
    pub mappings: String,
}

#[bridge(object, js_name = "JsOutput")]
pub struct OutputObject {
    pub code: String,
    /// Source map object. Absent when source maps are disabled.
    pub map: Option<SourceMap>,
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
    let encoded_mappings = output.map.as_ref().map(|map| map.encode_mappings());
    let (mappings, names): (&str, &[String]) = match (&output.map, &encoded_mappings) {
        (Some(map), Some(mappings)) => (mappings.as_str(), &map.names),
        _ => ("", &[]),
    };
    let names_size: usize = names.iter().map(|name| 4 + name.len()).sum();
    let size = 16
        + output.code.len()
        + mappings.len()
        + names_size
        + ast_ffi::diagnostics_buffer_size(&output.diagnostics);
    let mut buffer = allocate(size)?;
    let bytes = buffer.as_mut();
    let header = [
        output.code.len() as u32,
        encoded_mappings
            .as_ref()
            .map_or(u32::MAX, |mappings| mappings.len() as u32),
        names.len() as u32,
        output.diagnostics.len() as u32,
    ];
    for (word, bytes) in header.into_iter().zip(bytes[..16].as_chunks_mut::<4>().0) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    let mut offset = 16;
    bytes[offset..offset + output.code.len()].copy_from_slice(output.code.as_bytes());
    offset += output.code.len();
    bytes[offset..offset + mappings.len()].copy_from_slice(mappings.as_bytes());
    offset += mappings.len();
    for name in names {
        let len = name.len() as u32;
        bytes[offset..offset + 4].copy_from_slice(&len.to_le_bytes());
        offset += 4;
        bytes[offset..offset + name.len()].copy_from_slice(name.as_bytes());
        offset += name.len();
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
/// when no diagnostics are present. Otherwise serialize into a Node-owned buffer.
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
    if output.diagnostics.is_empty() {
        return match output.map {
            None => Ok(Either3::A(String::into_native(output.code))),
            Some(map) => Ok(Either3::B((
                String::into_native(output.code),
                String::into_native(map.encode_mappings()),
                map.names.into_iter().map(String::into_native).collect(),
            ))),
        };
    }
    output_to_buffer(source, source_utf16_len, output, |size| {
        create_buffer(env, size)
    })
    .map(Either3::C)
}
