use std::{alloc::Layout, mem::size_of, ptr::NonNull, slice};

use swc_next_allocator::{
    Allocator,
    vec::{ArenaIndexVec, ArenaVec},
};

use super::{SECTION_COUNT, metadata};
use crate::{Ast, AstCtx, Comment, ExtraDataUnit, NodeId, NodeKind, NodePayload, Span};

/// Arena storage reserved for the tables of an incoming AST.
#[doc(hidden)]
pub struct Input<'a> {
    allocator: &'a Allocator,
    tables: [(NonNull<u8>, usize); SECTION_COUNT],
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
        let layouts = [
            Layout::array::<Span>(nodes).unwrap(),
            Layout::array::<NodeKind>(nodes).unwrap(),
            Layout::array::<u8>(nodes).unwrap(),
            Layout::array::<NodePayload>(nodes).unwrap(),
            Layout::array::<ExtraDataUnit>(extra).unwrap(),
            Layout::array::<u8>(source).unwrap(),
            Layout::array::<u8>(strings).unwrap(),
            Layout::array::<Comment>(comments).unwrap(),
        ];
        let tables = layouts.map(|layout| {
            let ptr = if layout.size() == 0 {
                NonNull::new(std::ptr::without_provenance_mut(layout.align())).unwrap()
            } else {
                allocator.alloc_layout(layout)
            };
            (ptr, layout.size())
        });
        Self { allocator, tables }
    }

    pub fn tables(&self) -> [(NonNull<u8>, usize); SECTION_COUNT] {
        self.tables
    }

    /// Takes ownership of the initialized tables without copying them.
    ///
    /// # Safety
    ///
    /// The matching host must initialize all tables with valid AST data. The
    /// tables must be exclusively available to the returned AST.
    pub unsafe fn into_ast(self, root: u32, flags: u32) -> AstCtx<'a> {
        let [
            (spans, _),
            (kinds, count),
            (node_flags, _),
            (payloads, _),
            extra,
            (source, source_size),
            strings,
            comments,
        ] = self.tables;
        let arena = self.allocator;
        let (source_type, lang) = metadata(flags).expect("invalid AST language flags");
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
            ast.nodes.cap = ast.nodes.len;
            ast.extra_data = ArenaIndexVec::from_vec(take_vec(extra, arena));
            ast.strings.set_plugin_extra(take_vec(strings, arena));
            ast.attached_comments = take_vec(comments, arena);
            AstCtx::from(ast)
        }
    }
}

unsafe fn take_vec<'a, T>(
    (ptr, bytes): (NonNull<u8>, usize),
    allocator: &'a Allocator,
) -> ArenaVec<'a, T> {
    let count = bytes / size_of::<T>();
    // SAFETY: The allocation and its initialized elements belong to the vector.
    unsafe { ArenaVec::from_raw_parts_in(ptr.cast::<T>().as_ptr(), count, count, allocator) }
}
