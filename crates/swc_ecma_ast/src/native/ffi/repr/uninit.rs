use std::{alloc::Layout, mem::size_of, ptr::NonNull};

use swc_next_allocator::{
    Allocator,
    vec::{ArenaIndexVec, ArenaVec},
};

use super::Tables;
use crate::{
    Ast, Comment, NodeId, NodeKind, Span,
    native::{ExtraDataUnit, ast_payload::NodePayload},
};

struct UninitTable {
    ptr: NonNull<u8>,
    len: usize,
    cap: usize,
}

impl UninitTable {
    fn new<T>(allocator: &Allocator, len: usize, capacity: usize) -> Self {
        let capacity = capacity.min(isize::MAX as usize / size_of::<T>());
        assert!(
            len <= capacity,
            "AST table exceeds the maximum allocation size"
        );
        let layout = Layout::array::<T>(capacity).unwrap();
        let ptr = if layout.size() == 0 {
            NonNull::<T>::dangling().cast()
        } else {
            allocator.alloc_layout(layout)
        };
        Self {
            ptr,
            len: len * size_of::<T>(),
            cap: layout.size(),
        }
    }

    fn buffer(&self) -> (NonNull<u8>, usize) {
        (self.ptr, self.len)
    }

    unsafe fn into_vec<'a, T>(self, allocator: &'a Allocator) -> ArenaVec<'a, T> {
        let count = self.len / size_of::<T>();
        let capacity = self.cap / size_of::<T>();
        // SAFETY: The allocation and its initialized elements belong to the vector.
        unsafe {
            ArenaVec::from_raw_parts_in(self.ptr.cast::<T>().as_ptr(), count, capacity, allocator)
        }
    }
}

/// Uninitialized arena storage for a new AST's columns.
pub struct UninitTables<'a> {
    allocator: &'a Allocator,
    tables: Tables<UninitTable>,
}

impl<'a> UninitTables<'a> {
    /// Allocates uninitialized storage for each column with a `(len, capacity)`
    /// pair in its native element units.
    pub fn new(
        allocator: &'a Allocator,
        (nodes, node_cap): (usize, usize),
        (extra, extra_cap): (usize, usize),
        (strings, string_cap): (usize, usize),
        (comments, comment_cap): (usize, usize),
    ) -> Self {
        let node_cap = node_cap
            .min(u32::MAX as usize)
            .min(isize::MAX as usize / size_of::<Span>());
        let extra_cap = extra_cap.min(u32::MAX as usize);
        Self {
            allocator,
            tables: Tables {
                spans: UninitTable::new::<Span>(allocator, nodes, node_cap),
                kinds: UninitTable::new::<NodeKind>(allocator, nodes, node_cap),
                flags: UninitTable::new::<u8>(allocator, nodes, node_cap),
                payloads: UninitTable::new::<NodePayload>(allocator, nodes, node_cap),
                extra: UninitTable::new::<ExtraDataUnit>(allocator, extra, extra_cap),
                strings: UninitTable::new::<u8>(allocator, strings, string_cap),
                comments: UninitTable::new::<Comment>(allocator, comments, comment_cap),
            },
        }
    }

    /// Returns the raw buffer addresses and byte lengths to initialize before adopting.
    pub fn buffers(&self) -> Tables<(NonNull<u8>, usize)> {
        Tables {
            spans: self.tables.spans.buffer(),
            kinds: self.tables.kinds.buffer(),
            flags: self.tables.flags.buffer(),
            payloads: self.tables.payloads.buffer(),
            extra: self.tables.extra.buffer(),
            strings: self.tables.strings.buffer(),
            comments: self.tables.comments.buffer(),
        }
    }

    /// Adopts the initialized storage without copying.
    ///
    /// # Safety
    ///
    /// All live column bytes must be initialized with valid native AST data
    /// for the given source and root. The storage must be exclusively available
    /// to the returned AST.
    pub unsafe fn into_ast(self, source: &'a str, root: NodeId) -> Ast<'a> {
        let Tables {
            spans,
            kinds,
            flags,
            payloads,
            extra,
            strings,
            comments,
        } = self.tables;
        let arena = self.allocator;
        // SAFETY: The caller supplies initialized tables with the native layout.
        unsafe {
            let mut ast = Ast::new(source, arena);
            ast.root = Some(root);
            ast.nodes.span = spans.ptr.cast();
            ast.nodes.kind = kinds.ptr.cast();
            ast.nodes.flags = flags.ptr.cast();
            ast.nodes.data = payloads.ptr.cast();
            ast.nodes.len = kinds.len as u32;
            ast.nodes.cap = kinds.cap as u32;
            ast.extra_data = ArenaIndexVec::from_vec(extra.into_vec(arena));
            ast.strings.adopt_extra(strings.into_vec(arena));
            ast.attached_comments = comments.into_vec(arena);
            ast
        }
    }
}
