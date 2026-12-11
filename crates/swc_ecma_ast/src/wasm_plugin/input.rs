use std::{alloc::Layout, mem::size_of, ptr::NonNull, slice};

use swc_next_allocator::{
    Allocator,
    vec::{ArenaIndexVec, ArenaVec},
};

use super::{SECTION_COUNT, metadata_unchecked};
use crate::{Ast, AstCtx, Comment, ExtraDataUnit, NodeId, NodeKind, NodePayload, Span};

/// Arena storage reserved for the tables of an incoming AST.
#[doc(hidden)]
pub struct Input<'a> {
    allocator: &'a Allocator,
    /// Pointer, live byte length and allocated byte capacity of each table.
    tables: [(NonNull<u8>, usize, usize); SECTION_COUNT],
}

impl<'a> Input<'a> {
    pub fn new(
        allocator: &'a Allocator,
        nodes: usize,
        extra: usize,
        source: usize,
        strings: usize,
        comments: usize,
    ) -> Self {
        // Match the parser's spare capacity so the first plugin mutation does
        // not immediately grow and copy a full table. Keep every table within
        // both Rust's layout limit and the wasm32 addressable range.
        let max_bytes = (isize::MAX as usize).min(u32::MAX as usize);
        let nodes_cap = nodes
            .saturating_add(nodes.div_ceil(2))
            .min(max_bytes / size_of::<Span>());
        let extra_cap = extra
            .saturating_add(extra.div_ceil(5))
            .min(max_bytes / size_of::<ExtraDataUnit>());
        let strings_cap = strings.saturating_add(strings.div_ceil(4)).min(max_bytes);
        let comments_cap = comments
            .saturating_add(comments.div_ceil(4))
            .min(max_bytes / size_of::<Comment>());
        assert!(
            nodes <= nodes_cap
                && extra <= extra_cap
                && source <= max_bytes
                && strings <= strings_cap
                && comments <= comments_cap,
            "Wasm AST table exceeds the maximum allocation size"
        );
        let layouts = [
            Layout::array::<Span>(nodes_cap).unwrap(),
            Layout::array::<NodeKind>(nodes_cap).unwrap(),
            Layout::array::<u8>(nodes_cap).unwrap(),
            Layout::array::<NodePayload>(nodes_cap).unwrap(),
            Layout::array::<ExtraDataUnit>(extra_cap).unwrap(),
            Layout::array::<u8>(source).unwrap(),
            Layout::array::<u8>(strings_cap).unwrap(),
            Layout::array::<Comment>(comments_cap).unwrap(),
        ];
        let lengths = [
            nodes * size_of::<Span>(),
            nodes * size_of::<NodeKind>(),
            nodes,
            nodes * size_of::<NodePayload>(),
            extra * size_of::<ExtraDataUnit>(),
            source,
            strings,
            comments * size_of::<Comment>(),
        ];
        let tables = std::array::from_fn(|index| {
            let layout = layouts[index];
            let len = lengths[index];
            let ptr = if layout.size() == 0 {
                NonNull::new(std::ptr::without_provenance_mut(layout.align())).unwrap()
            } else {
                allocator.alloc_layout(layout)
            };
            (ptr, len, layout.size())
        });
        Self { allocator, tables }
    }

    /// Live table ranges used by the host to copy the AST into this input.
    pub fn tables(&self) -> [(NonNull<u8>, usize); SECTION_COUNT] {
        self.tables.map(|(ptr, len, _)| (ptr, len))
    }

    /// Takes ownership of the initialized tables without copying them.
    ///
    /// # Safety
    ///
    /// The matching host must initialize all tables with valid AST data. The
    /// tables must be exclusively available to the returned AST.
    pub unsafe fn into_ast(self, root: u32, flags: u32) -> AstCtx<'a> {
        let [
            (spans, _, _),
            (kinds, count, kinds_cap),
            (node_flags, _, _),
            (payloads, _, _),
            extra,
            (source, source_size, _),
            strings,
            comments,
        ] = self.tables;
        let arena = self.allocator;
        // SAFETY: The host produces the flags from a valid `SourceType` and `Lang`.
        let (source_type, lang) = unsafe { metadata_unchecked(flags) };
        // SAFETY: The caller supplies initialized tables with the native layout.
        unsafe {
            let source = slice::from_raw_parts(source.as_ptr(), source_size);
            let mut ast = Ast::new(std::str::from_utf8_unchecked(source), arena);
            ast.set_source_metadata(source_type, lang);
            ast.root = Some(NodeId::from_raw(root));
            ast.nodes.span = spans.cast();
            ast.nodes.kind = kinds.cast();
            ast.nodes.flags = node_flags.cast();
            ast.nodes.data = payloads.cast();
            ast.nodes.len = count as u32;
            ast.nodes.cap = kinds_cap as u32;
            ast.extra_data = ArenaIndexVec::from_vec(take_vec(extra, arena));
            ast.strings.set_plugin_extra(take_vec(strings, arena));
            ast.attached_comments = take_vec(comments, arena);
            AstCtx::from(ast)
        }
    }
}

unsafe fn take_vec<'a, T>(
    (ptr, len, cap): (NonNull<u8>, usize, usize),
    allocator: &'a Allocator,
) -> ArenaVec<'a, T> {
    let count = len / size_of::<T>();
    let capacity = cap / size_of::<T>();
    // SAFETY: The allocation and its initialized elements belong to the vector.
    unsafe { ArenaVec::from_raw_parts_in(ptr.cast::<T>().as_ptr(), count, capacity, allocator) }
}
