use std::{
    alloc::Layout,
    marker::PhantomData,
    mem::{MaybeUninit, size_of},
    ptr::{self, NonNull},
};

use swc_next_allocator::{
    Allocator,
    vec::{ArenaIndexVec, ArenaVec},
};

use super::Tables;
use crate::{
    Ast, Comment, Lang, NodeId, NodeKind, SourceType, Span,
    native::{ExtraDataUnit, NodeData, ast_payload::NodePayload, string_pool::StringPool},
};

fn clamp_capacity<T>(capacity: usize) -> usize {
    capacity
        .min(u32::MAX as usize)
        .min(isize::MAX as usize / size_of::<T>())
}

fn alloc_table<T>(allocator: &'static Allocator, capacity: usize) -> NonNull<T> {
    let layout = Layout::array::<T>(capacity).unwrap();
    if layout.size() == 0 {
        NonNull::dangling()
    } else {
        allocator.alloc_layout(layout).cast()
    }
}

/// Uninitialized arena storage laid out as a real [`Ast`].
#[repr(C)]
pub struct UninitAst {
    ast: MaybeUninit<Ast<'static>>,
    nodes: u32,
    extra: u32,
    strings: u32,
    comments: u32,
}

const _: () = assert!(std::mem::offset_of!(UninitAst, ast) == 0);

impl UninitAst {
    /// Allocates uninitialized storage for each column with a `(len, capacity)`
    /// pair in its native element units.
    pub fn new(
        allocator: &'static Allocator,
        (nodes, node_cap): (usize, usize),
        (extra, extra_cap): (usize, usize),
        (strings, string_cap): (usize, usize),
        (comments, comment_cap): (usize, usize),
    ) -> Self {
        let node_cap = clamp_capacity::<Span>(node_cap);
        assert!(
            nodes <= node_cap,
            "AST table exceeds the maximum allocation size"
        );
        let extra_cap = clamp_capacity::<ExtraDataUnit>(extra_cap);
        assert!(
            extra <= extra_cap,
            "AST table exceeds the maximum allocation size"
        );
        let string_cap = clamp_capacity::<u8>(string_cap);
        assert!(
            strings <= string_cap,
            "AST table exceeds the maximum allocation size"
        );
        let comment_cap = clamp_capacity::<Comment>(comment_cap);
        assert!(
            comments <= comment_cap,
            "AST table exceeds the maximum allocation size"
        );

        let span = alloc_table::<Span>(allocator, node_cap);
        let kind = alloc_table::<NodeKind>(allocator, node_cap);
        let flags = alloc_table::<u8>(allocator, node_cap);
        let data = alloc_table::<NodePayload>(allocator, node_cap);
        let extra_data = alloc_table::<ExtraDataUnit>(allocator, extra_cap);
        let strings_extra = alloc_table::<u8>(allocator, string_cap);
        let comments_data = alloc_table::<Comment>(allocator, comment_cap);

        let mut node_data = NodeData::new_in(allocator);
        node_data.span = span;
        node_data.kind = kind;
        node_data.flags = flags;
        node_data.data = data;
        node_data.cap = u32::try_from(node_cap).expect("node capacity exceeds u32");
        // SAFETY: The pointer was allocated for `node_cap` elements of `ExtraDataUnit`.
        let extra_vec =
            unsafe { ArenaVec::from_raw_parts_in(extra_data.as_ptr(), 0, extra_cap, allocator) };
        let extra_data = ArenaIndexVec::from_vec(extra_vec);
        // SAFETY: The pointer was allocated for `string_cap` bytes.
        let strings_extra = unsafe {
            ArenaVec::from_raw_parts_in(strings_extra.as_ptr(), 0, string_cap, allocator)
        };
        let strings_pool = StringPool::with_raw_extra(allocator, "", strings_extra);
        // SAFETY: The pointer was allocated for `comment_cap` comments.
        let comments_vec = unsafe {
            ArenaVec::from_raw_parts_in(comments_data.as_ptr(), 0, comment_cap, allocator)
        };

        let mut ast = MaybeUninit::<Ast<'static>>::uninit();
        let ptr = ast.as_mut_ptr();
        // SAFETY: Each field is written exactly once through `addr_of_mut!`;
        // the backing element buffers remain uninitialized until the host writes them.
        unsafe {
            ptr::write(ptr::addr_of_mut!((*ptr).allocator), allocator);
            ptr::write(ptr::addr_of_mut!((*ptr).root), None);
            ptr::write(ptr::addr_of_mut!((*ptr).source_type), SourceType::Module);
            ptr::write(ptr::addr_of_mut!((*ptr).lang), Lang::Js);
            ptr::write(ptr::addr_of_mut!((*ptr).attached_comments), comments_vec);
            ptr::write(ptr::addr_of_mut!((*ptr).nodes), node_data);
            ptr::write(ptr::addr_of_mut!((*ptr).extra_data), extra_data);
            ptr::write(ptr::addr_of_mut!((*ptr).strings), strings_pool);
            ptr::write(ptr::addr_of_mut!((*ptr)._brand), PhantomData);
        }
        Self {
            ast,
            nodes: u32::try_from(nodes).expect("node count exceeds u32"),
            extra: u32::try_from(extra).expect("extra count exceeds u32"),
            strings: u32::try_from(strings).expect("string count exceeds u32"),
            comments: u32::try_from(comments).expect("comment count exceeds u32"),
        }
    }

    /// Returns the raw buffer addresses, live byte lengths, and byte capacities.
    pub fn buffers(&self) -> Tables<(NonNull<u8>, usize, usize)> {
        let ast = self.ast.as_ptr();
        // SAFETY: Every field of the `Ast` is initialized; only the backing
        // element buffers are uninitialized.
        unsafe {
            let nodes = &*ptr::addr_of!((*ast).nodes);
            let extra = &*ptr::addr_of!((*ast).extra_data);
            let strings = &*ptr::addr_of!((*ast).strings);
            let comments = &*ptr::addr_of!((*ast).attached_comments);
            let node_len = self.nodes as usize;
            let node_cap = nodes.capacity();
            Tables {
                spans: (
                    NonNull::new_unchecked(nodes.span.as_ptr().cast()),
                    node_len * size_of::<Span>(),
                    node_cap * size_of::<Span>(),
                ),
                kinds: (
                    NonNull::new_unchecked(nodes.kind.as_ptr().cast()),
                    node_len * size_of::<NodeKind>(),
                    node_cap * size_of::<NodeKind>(),
                ),
                flags: (
                    NonNull::new_unchecked(nodes.flags.as_ptr().cast()),
                    node_len,
                    node_cap,
                ),
                payloads: (
                    NonNull::new_unchecked(nodes.data.as_ptr().cast()),
                    node_len * size_of::<NodePayload>(),
                    node_cap * size_of::<NodePayload>(),
                ),
                extra: (
                    NonNull::new_unchecked(extra.as_ptr().cast_mut().cast::<u8>()),
                    self.extra as usize * size_of::<ExtraDataUnit>(),
                    extra.capacity() * size_of::<ExtraDataUnit>(),
                ),
                strings: (
                    NonNull::new_unchecked(strings.extra_ptr().cast_mut()),
                    self.strings as usize,
                    strings.extra_capacity(),
                ),
                comments: (
                    NonNull::new_unchecked(comments.as_ptr().cast_mut().cast::<u8>()),
                    self.comments as usize * size_of::<Comment>(),
                    comments.capacity() * size_of::<Comment>(),
                ),
            }
        }
    }

    /// Wraps an already initialized AST for replacement inputs.
    pub fn from_ast(ast: Ast<'static>) -> Self {
        Self {
            ast: MaybeUninit::new(ast),
            nodes: 0,
            extra: 0,
            strings: 0,
            comments: 0,
        }
    }

    /// Finalizes the initialized storage in place without copying.
    ///
    /// # Safety
    ///
    /// All live column bytes must be initialized with valid native AST data
    /// for the given source and root. The storage must be exclusively available
    /// to the resulting AST.
    pub unsafe fn commit(&mut self, source: &'static str, root: NodeId) {
        let ptr = self.ast.as_mut_ptr();
        // SAFETY: The host initialized all element buffers; setting lengths,
        // source and root completes the `Ast` initialization.
        unsafe {
            ptr::write(ptr::addr_of_mut!((*ptr).root), Some(root));
            (*ptr::addr_of_mut!((*ptr).nodes)).len = self.nodes;
            (*ptr::addr_of_mut!((*ptr).extra_data)).set_len(self.extra as usize);
            (*ptr::addr_of_mut!((*ptr).attached_comments)).set_len(self.comments as usize);
            let strings_pool = &mut *ptr::addr_of_mut!((*ptr).strings);
            strings_pool.set_source(source);
            strings_pool.set_extra_len(self.strings as usize);
        }
    }

    /// Drops the initialized AST in place without freeing its storage.
    ///
    /// # Safety
    ///
    /// The AST must be initialized and must not be used afterwards.
    pub unsafe fn drop_in_place(&mut self) {
        unsafe { self.ast.assume_init_drop() };
    }

    /// Returns a pointer to the AST storage.
    ///
    /// The pointer is valid after [`commit`](Self::commit) or
    /// [`from_ast`](Self::from_ast).
    pub fn ast_ptr(&self) -> *const Ast<'static> {
        self.ast.as_ptr()
    }

    /// Returns the initialized AST.
    ///
    /// # Safety
    ///
    /// The input must be committed (or created by [`from_ast`](Self::from_ast)).
    pub unsafe fn ast(&self) -> &Ast<'static> {
        unsafe { self.ast.assume_init_ref() }
    }

    /// Returns the initialized AST mutably.
    ///
    /// # Safety
    ///
    /// The input must be committed (or created by [`from_ast`](Self::from_ast)).
    pub unsafe fn ast_mut(&mut self) -> &mut Ast<'static> {
        unsafe { self.ast.assume_init_mut() }
    }

    /// Adopts the initialized storage without copying.
    ///
    /// # Safety
    ///
    /// All live column bytes must be initialized with valid native AST data
    /// for the given source and root. The storage must be exclusively available
    /// to the returned AST.
    pub unsafe fn into_ast(mut self, source: &'static str, root: NodeId) -> Ast<'static> {
        unsafe {
            self.commit(source, root);
            self.ast.assume_init()
        }
    }
}
