//! For internal SWC Next use only. These APIs and packed option/result
//! formats do not follow semantic versioning and may change in any release.
//! Use matching `@swc-next/protocol/minify` helpers and native/Wasm bindings.
//!
//! Binary source minification bridge. Options use a 12-byte little-endian
//! header (format version, packed generator config, and flags), optionally
//! followed by a length-prefixed UTF-8 filename and/or a binary-encoded
//! minifier config. Empty options select defaults.
//! Output uses the shared [`crate::js::bridge`] output format.

use std::collections::BTreeMap;

#[cfg(not(target_family = "wasm"))]
use swc_next_bridge::napi;
use swc_next_bridge::{BridgeDecode, bridge};

use super::{
    JsCompressConfig, JsDefineValue, JsMangleConfig, JsManglePropsConfig, JsMinifierConfig,
    JsMinifyTarget, minify_js,
};
use crate::{
    BoolOr,
    js::{
        CommentsOption, JsMinifyApiOptions,
        bridge::{
            self as js_bridge,
            reader::{Reader, decode_opt_bool},
        },
        generator::JsGeneratorConfig,
    },
};

/// Options for minifying JavaScript source.
#[bridge(object)]
#[derive(Default)]
pub struct MinifyApiOptions {
    /// Source filename used for source maps.
    pub filename: Option<String>,
    /// Source map generation.
    ///
    /// @default false
    pub source_map: Option<bool>,
    /// Newest syntax compression can introduce. Defaults to ES2019.
    #[bridge(ts_type = "MinifyTarget")]
    pub target: Option<JsMinifyTarget>,
    /// Comment policy.
    pub comments: Option<CommentsOption>,
    /// Minifier configuration.
    #[bridge(ts_type = "MinifierConfig")]
    pub minifier: Option<JsMinifierConfig>,
    /// Generator configuration.
    pub generator: Option<JsGeneratorConfig>,
}

impl From<MinifyApiOptions> for JsMinifyApiOptions {
    fn from(options: MinifyApiOptions) -> Self {
        Self {
            filename: options.filename,
            source_map: options.source_map,
            target: options.target,
            comments: options.comments,
            minifier: options.minifier,
            generator: options.generator,
        }
    }
}

/// Number of two-bit optional booleans of [`JsCompressConfig`], in field order.
const COMPRESS_FLAGS: usize = 33;

/// Decode `false`, `true`, or an options object from a two-bit mode.
fn decode_bool_or<T>(bits: u32, decode: impl FnOnce() -> Option<T>) -> Option<Option<BoolOr<T>>> {
    match bits & 3 {
        0 => Some(None),
        1 => Some(Some(BoolOr::Bool(false))),
        2 => Some(Some(BoolOr::Bool(true))),
        3 => decode().map(|options| Some(BoolOr::Options(options))),
        _ => unreachable!(),
    }
}

fn decode_strings(reader: &mut Reader<'_>) -> Option<Vec<String>> {
    let count = reader.read_u32()? as usize;
    let mut values = Vec::with_capacity(count.min(64));
    for _ in 0..count {
        values.push(reader.read_string()?);
    }
    Some(values)
}

fn decode_defines(reader: &mut Reader<'_>) -> Option<BTreeMap<String, JsDefineValue>> {
    let count = reader.read_u32()? as usize;
    let mut defines = BTreeMap::new();
    for _ in 0..count {
        let key = reader.read_string()?;
        let value = match reader.read_u8()? {
            0 => JsDefineValue::Null,
            1 => JsDefineValue::Boolean(false),
            2 => JsDefineValue::Boolean(true),
            3 => JsDefineValue::Number(reader.read_f64()?),
            4 => JsDefineValue::String(reader.read_string()?),
            _ => return None,
        };
        defines.insert(key, value);
    }
    Some(defines)
}

fn decode_compress(reader: &mut Reader<'_>) -> Option<JsCompressConfig> {
    let mut flags = [None; COMPRESS_FLAGS];
    for chunk in flags.chunks_mut(16) {
        let word = reader.read_u32()?;
        if chunk.len() < 16 && word >> (chunk.len() * 2) != 0 {
            return None;
        }
        for (index, flag) in chunk.iter_mut().enumerate() {
            *flag = decode_opt_bool(word >> (index * 2))?;
        }
    }
    let presence = reader.read_u8()?;
    if presence & !0x3 != 0 {
        return None;
    }
    let defines = if presence & 0x1 != 0 {
        Some(decode_defines(reader)?)
    } else {
        None
    };
    let pure_funcs = if presence & 0x2 != 0 {
        Some(decode_strings(reader)?)
    } else {
        None
    };
    let [
        arrows,
        blocks,
        booleans,
        collapse_vars,
        comparisons,
        conditionals,
        const_to_let,
        dead_code,
        directives,
        drop_console,
        drop_debugger,
        evaluate,
        global_defs,
        hoist_funs,
        hoist_vars,
        if_return,
        iife_params,
        inline,
        join_vars,
        keep_class_names,
        keep_fargs,
        keep_fn_names,
        loops,
        negate_iife,
        pristine_globals,
        properties,
        reduce_funcs,
        reduce_vars,
        sequences,
        side_effects,
        typeofs,
        top_level,
        unused,
    ] = flags;
    Some(JsCompressConfig {
        arrows,
        blocks,
        booleans,
        collapse_vars,
        comparisons,
        conditionals,
        const_to_let,
        dead_code,
        defines,
        directives,
        drop_console,
        drop_debugger,
        evaluate,
        global_defs,
        hoist_funs,
        hoist_vars,
        if_return,
        iife_params,
        inline,
        join_vars,
        keep_class_names,
        keep_fargs,
        keep_fn_names,
        loops,
        negate_iife,
        pristine_globals,
        properties,
        pure_funcs,
        reduce_funcs,
        reduce_vars,
        sequences,
        side_effects,
        typeofs,
        top_level,
        unused,
    })
}

fn decode_mangle_props(reader: &mut Reader<'_>) -> Option<JsManglePropsConfig> {
    let flags = u32::from(reader.read_u8()?);
    let builtins = decode_opt_bool(flags)?;
    let keep_quoted = decode_opt_bool(flags >> 2)?;
    let undeclared = decode_opt_bool(flags >> 4)?;
    let regex = if flags & 0x40 != 0 {
        Some(reader.read_string()?)
    } else {
        None
    };
    let reserved = if flags & 0x80 != 0 {
        Some(decode_strings(reader)?)
    } else {
        None
    };
    Some(JsManglePropsConfig {
        builtins,
        keep_quoted,
        regex,
        reserved,
        undeclared,
    })
}

fn decode_mangle(reader: &mut Reader<'_>) -> Option<JsMangleConfig> {
    let flags = u32::from(reader.read_u16()?);
    if flags & !0x7ff != 0 {
        return None;
    }
    let keep_class_names = decode_opt_bool(flags)?;
    let keep_fn_names = decode_opt_bool(flags >> 2)?;
    let top_level = decode_opt_bool(flags >> 4)?;
    let char_freq = decode_opt_bool(flags >> 9)?;
    let reserved = if flags & 0x100 != 0 {
        Some(decode_strings(reader)?)
    } else {
        None
    };
    let props = decode_bool_or(flags >> 6, || decode_mangle_props(reader))?;
    Some(JsMangleConfig {
        char_freq,
        keep_class_names,
        keep_fn_names,
        props,
        reserved,
        top_level,
    })
}

// One-based edition index in packages/protocol/minify.js. Zero means omitted.
fn decode_target(index: u32) -> Option<Option<JsMinifyTarget>> {
    use JsMinifyTarget::*;
    const TARGETS: &[JsMinifyTarget] = &[
        Es5, Es2015, Es2016, Es2017, Es2018, Es2019, Es2020, Es2021, Es2022, Es2023, Es2024,
        Es2025, Es2026, EsNext,
    ];
    if index == 0 {
        return Some(None);
    }
    TARGETS.get((index - 1) as usize).copied().map(Some)
}

fn decode_minifier(reader: &mut Reader<'_>) -> Option<JsMinifierConfig> {
    let flags = u32::from(reader.read_u8()?);
    let target = decode_target(flags >> 4)?;
    let compress = decode_bool_or(flags, || decode_compress(reader))?;
    let mangle = decode_bool_or(flags >> 2, || decode_mangle(reader))?;
    Some(JsMinifierConfig {
        compress,
        mangle,
        target,
    })
}

/// Decode the packed minify configuration without copying the input buffer.
pub fn decode_options(bytes: &[u8]) -> Option<Option<MinifyApiOptions>> {
    if bytes.is_empty() {
        return Some(None);
    }
    let mut reader = Reader::new(bytes, 0);
    if reader.read_u32()? != 1 {
        return None;
    }
    let generator = <Option<JsGeneratorConfig> as BridgeDecode>::decode(reader.read_u32()?)?;
    let flags = reader.read_u32()?;
    let target = decode_target(flags >> 6)?;
    let source_map = decode_opt_bool(flags)?;
    let comments = match (flags >> 2) & 3 {
        0 => None,
        1 => Some(CommentsOption::All),
        2 => Some(CommentsOption::None),
        _ => return None,
    };
    let filename = if flags & 0x10 != 0 {
        Some(reader.read_string()?)
    } else {
        None
    };
    let minifier = if flags & 0x20 != 0 {
        Some(decode_minifier(&mut reader)?)
    } else {
        None
    };
    if !reader.is_done() {
        return None;
    }
    Some(Some(MinifyApiOptions {
        filename,
        target,
        source_map,
        comments,
        minifier,
        generator,
    }))
}

/// # Safety
/// `source` must be valid UTF-8 and `source_utf16_len` must match its UTF-16 length.
pub unsafe fn minify_to_buffer(
    source: &[u8],
    source_utf16_len: u32,
    options: &[u8],
) -> Result<Vec<u8>, String> {
    let options =
        decode_options(options).ok_or_else(|| "invalid bridge value for `options`".to_owned())?;
    let source = unsafe { std::str::from_utf8_unchecked(source) };
    let output = minify_js(source, options.unwrap_or_default().into());
    Ok(js_bridge::output_to_vec(source, source_utf16_len, output))
}

/// Return code (and raw source map mappings/names) through the native string bridge
/// when no diagnostics are present. Otherwise serialize into a Node-owned buffer.
///
/// # Safety
/// `source` must be valid UTF-8 and `source_utf16_len` must match its UTF-16 length.
#[cfg(not(target_family = "wasm"))]
pub unsafe fn minify_to_node_output(
    env: &napi::Env,
    source: &[u8],
    source_utf16_len: u32,
    options: &[u8],
) -> napi::Result<js_bridge::NodeJsOutput> {
    let options = decode_options(options).ok_or_else(|| {
        napi::Error::new(
            napi::Status::InvalidArg,
            "invalid bridge value for `options`",
        )
    })?;
    let source = unsafe { std::str::from_utf8_unchecked(source) };
    let output = minify_js(source, options.unwrap_or_default().into());
    js_bridge::output_to_node(env, source, source_utf16_len, output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack_mangle_flags(mangle_flags: u16, tail: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&1u32.to_le_bytes()); // version
        bytes.extend_from_slice(&0u32.to_le_bytes()); // generator
        bytes.extend_from_slice(&0x20u32.to_le_bytes()); // flags: minifier present
        bytes.push(3 << 2); // minifier: mangle = object
        bytes.extend_from_slice(&mangle_flags.to_le_bytes());
        bytes.extend_from_slice(tail);
        bytes
    }

    fn decode_mangle_flags(mangle_flags: u16, tail: &[u8]) -> Option<JsMangleConfig> {
        let bytes = pack_mangle_flags(mangle_flags, tail);
        let options = decode_options(&bytes)??;
        let minifier = options.minifier?;
        match minifier.mangle? {
            BoolOr::Options(mangle) => Some(mangle),
            BoolOr::Bool(_) => None,
        }
    }

    #[test]
    fn decode_mangle_char_freq() {
        let omitted = decode_mangle_flags(0, &[]).unwrap();
        assert_eq!(omitted.char_freq, None);

        let disabled = decode_mangle_flags(1 << 9, &[]).unwrap();
        assert_eq!(disabled.char_freq, Some(false));

        let enabled = decode_mangle_flags(2 << 9, &[]).unwrap();
        assert_eq!(enabled.char_freq, Some(true));

        let combined_flags = 2 | (1 << 2) | (2 << 4) | (2 << 6) | 0x100 | (1 << 9);
        let mut tail = Vec::new();
        tail.extend_from_slice(&1u32.to_le_bytes());
        tail.extend_from_slice(&1u32.to_le_bytes());
        tail.push(b'a');
        let combined = decode_mangle_flags(combined_flags, &tail).unwrap();
        assert_eq!(combined.keep_class_names, Some(true));
        assert_eq!(combined.keep_fn_names, Some(false));
        assert_eq!(combined.top_level, Some(true));
        assert!(matches!(combined.props, Some(BoolOr::Bool(true))));
        assert_eq!(combined.reserved.as_deref(), Some(&["a".to_owned()][..]));
        assert_eq!(combined.char_freq, Some(false));

        assert!(decode_options(&pack_mangle_flags(3 << 9, &[])).is_none());
        assert!(decode_options(&pack_mangle_flags(1 << 11, &[])).is_none());
    }
}
