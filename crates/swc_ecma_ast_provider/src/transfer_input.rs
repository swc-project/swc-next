use std::{mem::MaybeUninit, ptr::NonNull, slice};

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{
    Ast, NodeId,
    ffi::repr::{self, UninitAst},
};

use crate::{
    abi::{InputAst, InputBuffer, InputHeader, InputMetadata, NO_ROOT, decode_metadata, sections},
    allocator::AstArena,
};

pub(crate) unsafe fn drop_ast_handle(ast: u32) {
    unsafe { (*(ast as *mut UninitAst)).drop_in_place() };
}

fn input_buffer((ptr, len, cap): (NonNull<u8>, usize, usize)) -> InputBuffer {
    InputBuffer {
        addr: ptr.as_ptr() as u32,
        len: u32::try_from(len).expect("input section length exceeds u32"),
        cap: u32::try_from(cap).expect("input section capacity exceeds u32"),
    }
}

/// Provider-owned state for one transform input.
///
/// `header` must stay the first field so the host can read the fixed-layout
/// [`InputHeader`] at the input handle address. Fields are dropped in order:
/// the AST is released before its arena and source buffer.
#[repr(C)]
pub(crate) struct Input {
    pub(crate) header: InputHeader,
    ast: Option<UninitAst>,
    arena: Option<AstArena>,
    source: Vec<MaybeUninit<u8>>,
    filename: Vec<u8>,
    diagnostics: String,
    root: u32,
    flags: u32,
    committed: bool,
}

impl Input {
    pub(crate) fn new() -> Self {
        Self {
            header: InputHeader::default(),
            ast: None,
            arena: None,
            source: Vec::new(),
            filename: Vec::new(),
            diagnostics: String::new(),
            root: 0,
            flags: 0,
            committed: false,
        }
    }

    pub(crate) fn prepare_ast(
        &mut self,
        nodes: usize,
        extra: usize,
        source_len: usize,
        strings: usize,
        comments: usize,
        root: u32,
        flags: u32,
    ) {
        assert!(self.ast.is_none(), "input AST already prepared");
        let arena = AstArena::new();
        let allocator = unsafe { arena.borrow() };
        let ast = UninitAst::new(
            allocator,
            (nodes, nodes.saturating_add(nodes.div_ceil(2))),
            (extra, extra.saturating_add(extra.div_ceil(5))),
            (strings, strings.saturating_add(strings.div_ceil(4))),
            (comments, comments.saturating_add(comments.div_ceil(4))),
        );
        let mut source = Vec::with_capacity(source_len);
        source.resize(source_len, MaybeUninit::uninit());
        let buffers = ast.buffers();
        let source_buffer = (
            NonNull::new(source.as_mut_ptr().cast::<u8>())
                .expect("source pointer must not be null"),
            source.len(),
            source.capacity(),
        );
        self.header.ast = InputAst {
            root,
            flags,
            sections: sections(buffers, source_buffer).map(input_buffer),
        };
        self.ast = Some(ast);
        self.arena = Some(arena);
        self.source = source;
        self.root = root;
        self.flags = flags;
        self.committed = false;
    }

    pub(crate) fn prepare_metadata(&mut self, filename_len: usize) {
        let mut filename = vec![0u8; filename_len];
        self.header.metadata = InputMetadata {
            filename: InputBuffer {
                addr: if filename.is_empty() {
                    0
                } else {
                    filename.as_mut_ptr() as u32
                },
                len: u32::try_from(filename.len()).expect("filename length exceeds u32"),
                cap: u32::try_from(filename.capacity()).expect("filename capacity exceeds u32"),
            },
            diagnostics: InputBuffer {
                addr: if self.diagnostics.is_empty() {
                    0
                } else {
                    self.diagnostics.as_ptr() as u32
                },
                len: u32::try_from(self.diagnostics.len()).expect("diagnostics length exceeds u32"),
                cap: u32::try_from(self.diagnostics.capacity())
                    .expect("diagnostics capacity exceeds u32"),
            },
        };
        self.filename = filename;
    }

    /// Commits the prepared AST from the host-written buffers.
    pub(crate) fn commit(&mut self) {
        if self.committed {
            return;
        }
        let source_ptr = self.source.as_ptr() as *const u8;
        let source_len = self.source.len();
        // SAFETY: The host wrote valid UTF-8 source bytes before committing.
        let source: &'static str =
            unsafe { std::str::from_utf8_unchecked(slice::from_raw_parts(source_ptr, source_len)) };
        let (source_type, lang) = unsafe { decode_metadata(self.flags) };
        let ast = self.ast.as_mut().expect("input AST not prepared");
        unsafe { ast.commit(source, NodeId::from_raw(self.root)) };
        unsafe { ast.ast_mut() }.set_source_metadata(source_type, lang);
        self.committed = true;
    }

    /// Returns `(ast_handle, arena_handle)` for the guest.
    pub(crate) fn split(&mut self) -> (u32, u32) {
        assert!(self.committed, "input must be committed before split");
        let ast = self.ast_handle();
        let arena = self.arena.as_ref().expect("input arena missing");
        (ast, (unsafe { arena.borrow() }) as *const Allocator as u32)
    }

    pub(crate) fn ast_handle(&mut self) -> u32 {
        self.ast.as_mut().expect("input AST not prepared") as *mut UninitAst as u32
    }

    /// Returns the initialized AST.
    ///
    /// # Safety
    ///
    /// The input must be entered and the AST handle invariants must hold.
    pub(crate) unsafe fn ast(&self) -> &Ast<'static> {
        debug_assert!(self.committed);
        unsafe { self.ast.as_ref().expect("input AST not prepared").ast() }
    }

    pub(crate) fn filename(&self) -> &str {
        std::str::from_utf8(&self.filename).expect("filename must be valid UTF-8")
    }

    pub(crate) fn push_diagnostic(&mut self, line: &str) {
        self.diagnostics.push_str(line);
        self.diagnostics.push('\n');
    }

    /// Refreshes the host-visible AST and diagnostics regions after a transform.
    pub(crate) fn sync_header(&mut self) {
        debug_assert!(self.committed);
        let (root, flags, sections) = {
            let ast = unsafe { self.ast() };
            let root = repr::root(ast).map_or(NO_ROOT, |root| root.index() as u32);
            let flags = ast.source_type() as u32 | (ast.lang() as u32) << 8;
            let buffers = repr::export_buffers(ast);
            let source = ast.source();
            let source_buffer = (
                NonNull::new(source.as_ptr() as *mut u8).expect("source pointer must not be null"),
                source.len(),
                source.len(),
            );
            (
                root,
                flags,
                sections(buffers, source_buffer).map(input_buffer),
            )
        };
        let diagnostics = InputBuffer {
            addr: if self.diagnostics.is_empty() {
                0
            } else {
                self.diagnostics.as_ptr() as u32
            },
            len: u32::try_from(self.diagnostics.len()).expect("diagnostics length exceeds u32"),
            cap: u32::try_from(self.diagnostics.capacity())
                .expect("diagnostics capacity exceeds u32"),
        };
        self.header.ast = InputAst {
            root,
            flags,
            sections,
        };
        self.header.metadata.diagnostics = diagnostics;
    }

    pub(crate) fn adopt_replacement(&mut self, replacement: UninitAst) {
        self.drop_ast();
        self.ast = Some(replacement);
        self.committed = true;
    }

    pub(crate) fn drop_ast(&mut self) {
        if let Some(mut ast) = self.ast.take() {
            unsafe { ast.drop_in_place() };
        }
    }
}
