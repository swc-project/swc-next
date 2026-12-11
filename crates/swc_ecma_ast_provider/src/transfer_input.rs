use std::{alloc::Layout, ptr::NonNull, slice};

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{AstCtx, NodeId, ffi::raw::ReservedTables};

use crate::abi::{SECTION_COUNT, decode_metadata, sections};

/// Storage reserved for an incoming AST transfer.
pub(crate) struct Input<'a> {
    tables: ReservedTables<'a>,
    source: (NonNull<u8>, usize),
}

impl<'a> Input<'a> {
    pub(crate) fn new(
        allocator: &'a Allocator,
        nodes: usize,
        extra: usize,
        source: usize,
        strings: usize,
        comments: usize,
    ) -> Self {
        // Match the parser's spare capacity so the first plugin mutation does
        // not immediately grow and copy a full table.
        let tables = ReservedTables::new(
            allocator,
            (nodes, nodes.saturating_add(nodes.div_ceil(2))),
            (extra, extra.saturating_add(extra.div_ceil(5))),
            (strings, strings.saturating_add(strings.div_ceil(4))),
            (comments, comments.saturating_add(comments.div_ceil(4))),
        );
        let ptr = if source == 0 {
            NonNull::dangling()
        } else {
            allocator.alloc_layout(Layout::array::<u8>(source).unwrap())
        };
        Self {
            tables,
            source: (ptr, source),
        }
    }

    pub(crate) fn tables(&self) -> [(NonNull<u8>, usize); SECTION_COUNT] {
        sections(self.tables.ranges(), self.source)
    }

    /// # Safety
    ///
    /// The host must initialize all sections with valid AST data, source bytes,
    /// and metadata. The returned AST must have exclusive access to the tables.
    pub(crate) unsafe fn into_ast(self, root: u32, flags: u32) -> AstCtx<'a> {
        let (ptr, len) = self.source;
        // SAFETY: The host transferred the original UTF-8 text and native AST.
        unsafe {
            let source = std::str::from_utf8_unchecked(slice::from_raw_parts(ptr.as_ptr(), len));
            let mut ast = self.tables.into_ast(source, NodeId::from_raw(root));
            let (source_type, lang) = decode_metadata(flags);
            ast.set_source_metadata(source_type, lang);
            AstCtx::from(ast)
        }
    }
}
