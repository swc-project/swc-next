//! Imports supplied by the Rust host. The outer context owns the recursion
//! budget across instances, including calls back into the same plugin.

use swc_next_formatter_host::{
    DispatchResult, EmbeddedDispatcher, EmbeddedError, FallbackReason, TextRequest,
};

use crate::{DispatchOutcome, Doc, FormatContext, InputKind};

#[link(wasm_import_module = "swc")]
unsafe extern "C" {
    fn host_format(
        language: *const u8,
        language_len: usize,
        source: *const u8,
        len: usize,
    ) -> usize;
    fn host_write_buffer(ptr: *mut u8);
}

pub(crate) struct Host;

impl EmbeddedDispatcher for Host {
    fn dispatch_text<'a>(
        &self,
        context: FormatContext<'a, '_>,
        request: TextRequest<'a, '_>,
    ) -> DispatchResult<Doc<'a>> {
        let fallback = DispatchOutcome::Fallback(FallbackReason::Unsupported);
        if context.input_kind() != InputKind::Document {
            return Ok(fallback);
        }
        // SAFETY: Both strings remain valid during the synchronous import.
        let len = unsafe {
            host_format(
                request.language.as_ptr(),
                request.language.len(),
                request.source.as_ptr(),
                request.source.len(),
            )
        };
        if len == 0 {
            return Ok(fallback);
        }

        // The decoder borrows the string pool for the life of the session.
        let mut bytes = context.allocator().vec();
        bytes.resize(len, 0_u8);
        // SAFETY: The host writes exactly the length it just returned, and
        // no other host call can replace that response in between.
        unsafe { host_write_buffer(bytes.as_mut_ptr()) };
        Doc::decode(context.allocator(), bytes.into_bump_slice())
            .map(DispatchOutcome::Formatted)
            .map_err(EmbeddedError::new)
    }
}
