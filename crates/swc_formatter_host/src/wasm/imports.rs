//! Reverse calls use the current context so the parent's depth limit still applies.

use std::path::Path;

use serde_json::{Map, Value};
use swc_next_formatter_core::{Doc, IndentStyle, LineEnding, PrintOptions};
use wasmtime::{Caller, Error, Linker, Memory};

use super::{
    Protocol,
    instance::{CONTEXT, State, read},
};
use crate::{DispatchOutcome, DispatchResult, FormatContext, InputKind};

pub(super) fn link(linker: &mut Linker<State>, protocol: Protocol) -> Result<(), Error> {
    match protocol {
        Protocol::SwcV1 => {
            linker.func_wrap("swc", "host_format", swc_format)?;
            linker.func_wrap("swc", "host_write_buffer", write_buffer)?;
        }
        Protocol::DprintV4 => {
            linker.func_wrap("dprint", "host_format", dprint_format)?;
            linker.func_wrap("dprint", "host_write_buffer", write_buffer)?;
            linker.func_wrap("dprint", "host_get_formatted_text", response_len)?;
            linker.func_wrap("dprint", "host_get_error_text", response_len)?;
            linker.func_wrap("dprint", "host_has_cancelled", || 0_u32)?;
            linker.func_wrap("env", "fd_write", fd_write)?;
        }
    }
    Ok(())
}

fn memory(caller: &mut Caller<'_, State>) -> Result<Memory, Error> {
    caller
        .get_export("memory")
        .and_then(|export| export.into_memory())
        .ok_or_else(|| Error::msg("missing plugin memory"))
}

fn response_len(caller: Caller<'_, State>) -> Result<u32, Error> {
    u32::try_from(caller.data().response.len()).map_err(|_| Error::msg("host response too large"))
}

fn write_buffer(mut caller: Caller<'_, State>, ptr: u32) -> Result<(), Error> {
    let response = std::mem::take(&mut caller.data_mut().response);
    Ok(memory(&mut caller)?.write(&mut caller, ptr as usize, &response)?)
}

fn utf8(memory: &[u8], ptr: u32, len: u32) -> Result<&str, Error> {
    str::from_utf8(read(memory, ptr, len)?).map_err(|_| Error::msg("invalid plugin UTF-8"))
}

fn dispatch<'a>(
    context: FormatContext<'a, '_>,
    language: &str,
    source: &str,
) -> DispatchResult<Doc<'a>> {
    context.embed_text_with(language, InputKind::Document, |arena| {
        arena.alloc_str(source)
    })
}

// SWC guests ask for an unprinted Doc by language. Zero means fallback.
fn swc_format(
    mut caller: Caller<'_, State>,
    language_ptr: u32,
    language_len: u32,
    source_ptr: u32,
    source_len: u32,
) -> Result<u32, Error> {
    let (bytes, state) = memory(&mut caller)?.data_and_store_mut(&mut caller);
    let language = utf8(bytes, language_ptr, language_len)?;
    let source = utf8(bytes, source_ptr, source_len)?;
    state.response = CONTEXT.with(|context| match dispatch(context, language, source) {
        Ok(DispatchOutcome::Formatted(doc)) => Ok(doc.encode()),
        Ok(DispatchOutcome::Fallback(_)) => Ok(Vec::new()),
        Err(error) => Err(Error::new(error)),
    })?;
    response_len(caller)
}

#[allow(
    clippy::too_many_arguments,
    reason = "dprint schema 4 import signature"
)]
fn dprint_format(
    mut caller: Caller<'_, State>,
    path_ptr: u32,
    path_len: u32,
    start: u32,
    end: u32,
    config_ptr: u32,
    config_len: u32,
    source_ptr: u32,
    source_len: u32,
) -> Result<u32, Error> {
    let (bytes, state) = memory(&mut caller)?.data_and_store_mut(&mut caller);
    state.response.clear();
    let path = Path::new(utf8(bytes, path_ptr, path_len)?);
    let language = path
        .extension()
        .or_else(|| path.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    let source = utf8(bytes, source_ptr, source_len)?;
    // A partial request must never become a whole-file format.
    if start != 0 || end != source_len {
        return Ok(0);
    }
    CONTEXT.with(|context| {
        let mut layout = context.print_options();
        if config_len != 0 {
            let Some(options) = overrides(layout, read(bytes, config_ptr, config_len)?) else {
                return Ok(0);
            };
            layout = options;
        }
        match dispatch(context.with_print_options(layout), language, source) {
            Ok(DispatchOutcome::Fallback(_)) => Ok(0),
            Ok(DispatchOutcome::Formatted(doc)) => {
                let text = doc.print(layout);
                if text == source {
                    return Ok(0);
                }
                state.response = text.into_bytes();
                Ok(1)
            }
            Err(error) => {
                state.response = error.to_string().into_bytes();
                Ok(2)
            }
        }
    })
}

// dprint Markdown passes an effective lineWidth for each fence. Decline
// language-specific overrides that the generic text dispatcher cannot express.
fn overrides(mut layout: PrintOptions, bytes: &[u8]) -> Option<PrintOptions> {
    let fields = serde_json::from_slice::<Map<String, Value>>(bytes).ok()?;
    for (name, value) in fields {
        match name.as_str() {
            "lineWidth" => layout.line_width = value.as_u64()?.try_into().ok()?,
            "indentWidth" => {
                layout.indent_width = u8::try_from(value.as_u64()?).ok()?.try_into().ok()?
            }
            "useTabs" => {
                layout.indent_style = if value.as_bool()? {
                    IndentStyle::Tab
                } else {
                    IndentStyle::Space
                }
            }
            "newLineKind" => {
                layout.line_ending = match value.as_str()? {
                    "lf" => LineEnding::Lf,
                    "crlf" => LineEnding::CrLf,
                    _ => return None,
                }
            }
            _ => return None,
        }
    }
    Some(layout)
}

// Acknowledge stdout and stderr writes without forwarding guest output to
// the application's streams. No file descriptors are opened by the host.
fn fd_write(
    mut caller: Caller<'_, State>,
    fd: u32,
    ptr: u32,
    count: u32,
    written: u32,
) -> Result<u32, Error> {
    if !matches!(fd, 1 | 2) {
        return Ok(8); // WASI EBADF
    }
    let memory = memory(&mut caller)?;
    let bytes = memory.data(&caller);
    let size = count
        .checked_mul(8)
        .ok_or_else(|| Error::msg("invalid iovec count"))?;
    let words = read(bytes, ptr, size)?.as_chunks::<4>().0;
    let mut total = 0_u32;
    for [ptr, len] in words.as_chunks::<2>().0 {
        let len = u32::from_le_bytes(*len);
        read(bytes, u32::from_le_bytes(*ptr), len)?;
        total = total
            .checked_add(len)
            .ok_or_else(|| Error::msg("invalid iovec length"))?;
    }
    memory.write(&mut caller, written as usize, &total.to_le_bytes())?;
    Ok(0)
}
