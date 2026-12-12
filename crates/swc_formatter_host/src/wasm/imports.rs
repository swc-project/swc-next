//! Reverse calls use the current context so the parent's depth limit still applies.

use swc_next_formatter_core::Doc;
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
