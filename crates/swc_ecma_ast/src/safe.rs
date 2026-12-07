//! Zero-cost branded safe AST API.
//!
//! All handles are wrapped in [`Key<'id, T>`], tying them at compile time to a
//! single [`Ast<'a, 'id>`] via an invariant lifetime brand `'id`. Enter a
//! branded scope safely through [`AstCtx::with`], [`AstCtx::with_mut`], or
//! [`guard!`] with [`AstCtx::borrow`] / [`AstCtx::borrow_mut`] / [`AstCtx::open`].
//!
//! ```
//! use swc_next_allocator::Allocator;
//! use swc_next_ecma_ast::{AstCtx, DUMMY_SP, safe};
//!
//! let alloc = Allocator::new();
//! let mut ctx = AstCtx::new("", &alloc);
//! ctx.with_mut(|ast| {
//!     let stmt = ast.stmt_empty_statement(DUMMY_SP);
//!     ast.set_root_statement(stmt);
//! });
//! safe::guard!(g);
//! let ast = ctx.borrow(g);
//! assert!(ast.root_statement().is_empty_statement(ast));
//! ```
//!
//! Handles from different AST scopes cannot be mixed:
//!
//! ```compile_fail,E0521
//! use swc_next_allocator::Allocator;
//! use swc_next_ecma_ast::AstCtx;
//!
//! let alloc = Allocator::new();
//! let a = AstCtx::new("", &alloc);
//! let b = AstCtx::new("", &alloc);
//! a.with(|ast_a| {
//!     let p = ast_a.root_program();
//!     b.with(|ast_b| {
//!         let _ = p.body(ast_b);
//!     });
//! });
//! ```
//!
//! Handles cannot escape their branded scope:
//!
//! ```compile_fail,E0521
//! use swc_next_allocator::Allocator;
//! use swc_next_ecma_ast::AstCtx;
//!
//! let alloc = Allocator::new();
//! let ctx = AstCtx::new("", &alloc);
//! let _escaped = ctx.with(|ast| ast.root_program());
//! ```
//!
//! Distinct [`guard!`] invocations produce incompatible brands:
//!
//! ```compile_fail,E0597
//! use swc_next_allocator::Allocator;
//! use swc_next_ecma_ast::{AstCtx, safe};
//!
//! let alloc = Allocator::new();
//! let a = AstCtx::new("", &alloc);
//! let b = AstCtx::new("", &alloc);
//! safe::guard!(ga);
//! safe::guard!(gb);
//! let ast_a = a.borrow(ga);
//! let ast_b = b.borrow(gb);
//! let p = ast_a.root_program();
//! let _ = p.body(ast_b);
//! ```

use std::{fmt, marker::PhantomData};

use swc_next_allocator::{
    Allocator, IndexSlice, hash_map::HashMap as ArenaHashMap, vec::ArenaVec, wtf8::Wtf8,
};

use crate::{
    Accessibility, AssignmentOperator, AstCtx, AstNode, AstUtf8, AstWtf8, BigIntLiteral,
    BinaryOperator, BindingPattern, ClassType, Comment, CommentKind, CommentPosition, Expr,
    FormalParameterKind,
    FormalParameterPattern, FunctionType, ImportOrExportKind, ImportPhase, Lang, LogicalOperator,
    MethodDefinitionKind, NodeId, NodeKind, Program, PropertyKind, SourceType, Span, Stmt,
    SubRange, TsMappedTypeModifier, TsMethodSignatureKind, TsModuleDeclarationKind,
    TsTypeOperatorKind, UnaryOperator, UpdateOperator, VariableKind,
    node_id::{NodeExtraDataId, SubRangeIterator as RawSubRangeIterator, SubRangeNode},
};

mod generated {
    mod ast_builder;
    pub(super) mod ast_node;
    mod ast_property;
    pub(super) mod ast_visitor;
}

pub use self::generated::ast_node::*;
pub use self::generated::ast_visitor::*;
pub use crate::TraverseAction;

/// Zero-sized invariant lifetime brand identifying a single AST instance.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Brand<'id>(PhantomData<fn(&'id ()) -> &'id ()>);

impl<'id> Brand<'id> {
    #[inline(always)]
    pub(crate) const fn new() -> Self {
        Self(PhantomData)
    }
}

/// Stack anchor used by [`guard!`] to pin a unique lifetime brand.
#[doc(hidden)]
pub struct Anchor(());

impl Anchor {
    #[doc(hidden)]
    #[inline(always)]
    pub const fn new() -> Self {
        Self(())
    }
}

impl Default for Anchor {
    #[inline(always)]
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Anchor {
    #[inline(always)]
    fn drop(&mut self) {}
}

/// Drops before its [`Anchor`], pinning `'id` between the two drop points so
/// distinct [`guard!`] invocations cannot unify their brands.
#[doc(hidden)]
pub struct DropGuard<'id> {
    _anchor: &'id Anchor,
    _brand: Brand<'id>,
}

impl Drop for DropGuard<'_> {
    #[inline(always)]
    fn drop(&mut self) {}
}

/// Linear token granting a unique invariant lifetime brand `'id`.
///
/// Create one on the stack with [`guard!`], then pass it to [`AstCtx::borrow`],
/// [`AstCtx::borrow_mut`], or [`AstCtx::open`].
pub struct Guard<'id>(Brand<'id>);

impl<'id> Guard<'id> {
    /// Creates a pinned `(DropGuard, Guard)` pair bound to `anchor`.
    ///
    /// # Safety
    ///
    /// Must only be called by [`guard!`], where both `anchor` and the returned
    /// `DropGuard` remain unnameable local bindings dropped in reverse
    /// declaration order at the end of their enclosing block.
    #[doc(hidden)]
    #[inline(always)]
    pub unsafe fn new(anchor: &'id Anchor) -> (DropGuard<'id>, Self) {
        (
            DropGuard {
                _anchor: anchor,
                _brand: Brand::new(),
            },
            Self(Brand::new()),
        )
    }
}

/// Creates a unique [`Guard<'id>`] bound to the current lexical scope.
///
/// Each invocation introduces a distinct invariant lifetime `'id`, preventing
/// handles from different ASTs from being mixed at compile time.
#[cfg(feature = "safe")]
#[macro_export]
#[doc(hidden)]
macro_rules! __safe_guard {
    ($name:ident) => {
        let anchor = $crate::safe::Anchor::new();
        // SAFETY: Both `anchor` and `_drop_guard` are hygienic bindings that
        // cannot be moved, dropped early, or reused; `_drop_guard` always
        // drops immediately before `anchor`.
        let (_drop_guard, $name) = unsafe { $crate::safe::Guard::new(&anchor) };
    };
}

#[doc(inline)]
pub use crate::__safe_guard as guard;

/// Zero-cost branded AST handle.
///
/// Wraps any AST handle (`Program`, `Expr`, `SubRange<T>`, `NodeExtraDataId<T>`,
/// `AstUtf8`, `AstWtf8`, `NodeId`, `Comment`) with the owning AST's invariant lifetime `'id`.
#[repr(transparent)]
#[derive(PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Key<'id, T> {
    pub(crate) raw: T,
    _brand: Brand<'id>,
}

impl<T: Clone> Clone for Key<'_, T> {
    #[inline(always)]
    fn clone(&self) -> Self {
        Self::new(self.raw.clone())
    }
}

impl<T: Copy> Copy for Key<'_, T> {}

impl<T: fmt::Debug> fmt::Debug for Key<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.raw.fmt(f)
    }
}

impl<'id, T> Key<'id, T> {
    #[inline(always)]
    pub(crate) const fn new(raw: T) -> Self {
        Self {
            raw,
            _brand: Brand::new(),
        }
    }

    /// Returns the underlying unbranded handle.
    #[inline(always)]
    pub fn into_raw(self) -> T {
        self.raw
    }
}

impl<'id, T: AstNode> Key<'id, T> {
    /// Returns this node's branded [`NodeId`].
    #[inline(always)]
    pub fn node_id(self) -> Key<'id, NodeId> {
        Key::new(self.raw.node_id())
    }
}

impl<'id> Key<'id, BigIntLiteral> {
    /// Computes the integer value from the raw literal text.
    #[inline]
    pub fn value(self, ast: &Ast<'_, 'id>) -> Option<num_bigint::BigInt> {
        self.raw.value(&ast.inner)
    }
}

impl<'id> Key<'id, Stmt> {
    /// Whether this statement marks its containing program as an ES module.
    #[inline]
    pub fn is_module_indicator(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_module_indicator(&ast.inner)
    }
}

impl<'id> Key<'id, Comment> {
    /// Returns the comment's source span.
    #[inline(always)]
    pub const fn span(self) -> Span {
        self.raw.span
    }

    /// Returns the byte offset this comment is attached to.
    #[inline(always)]
    pub const fn attached_to(self) -> u32 {
        self.raw.attached_to
    }

    /// Returns whether this is a line or block comment.
    #[inline(always)]
    pub const fn kind(self) -> CommentKind {
        self.raw.kind
    }

    /// Returns whether this comment is leading or trailing.
    #[inline(always)]
    pub const fn position(self) -> CommentPosition {
        self.raw.position
    }

    /// Returns the comment text handle inside `ast`'s source buffer.
    #[inline]
    pub fn value(self, ast: &Ast<'_, 'id>) -> Key<'id, AstUtf8> {
        Key::new(self.raw.value(ast.source().as_bytes()))
    }
}

impl<'id> Key<'id, AstUtf8> {
    pub const EMPTY: Self = Self::new(AstUtf8::EMPTY);

    #[inline(always)]
    pub const fn len(self) -> u32 {
        self.raw.len()
    }

    #[inline(always)]
    pub const fn is_empty(self) -> bool {
        self.raw.is_empty()
    }
}

impl Default for Key<'_, AstUtf8> {
    #[inline(always)]
    fn default() -> Self {
        Self::EMPTY
    }
}

impl<'id> Key<'id, AstWtf8> {
    pub const EMPTY: Self = Self::new(AstWtf8::EMPTY);

    #[inline(always)]
    pub const fn len(self) -> u32 {
        self.raw.len()
    }

    #[inline(always)]
    pub const fn is_empty(self) -> bool {
        self.raw.is_empty()
    }
}

impl Default for Key<'_, AstWtf8> {
    #[inline(always)]
    fn default() -> Self {
        Self::EMPTY
    }
}

impl<'id> From<Key<'id, AstUtf8>> for Key<'id, AstWtf8> {
    #[inline(always)]
    fn from(value: Key<'id, AstUtf8>) -> Self {
        Self::new(AstWtf8::from(value.raw))
    }
}

impl<'id> From<Key<'id, FormalParameterPattern>> for Key<'id, BindingPattern> {
    #[inline(always)]
    fn from(pattern: Key<'id, FormalParameterPattern>) -> Self {
        Self::new(BindingPattern::from(pattern.raw))
    }
}

mod sealed {
    use super::*;

    pub trait SubRangeItem<'id>: Sized {
        type Raw: SubRangeNode;

        fn into_raw(self) -> Self::Raw;
    }

    impl<'id, T: AstNode> SubRangeItem<'id> for Key<'id, T> {
        type Raw = T;

        #[inline(always)]
        fn into_raw(self) -> Self::Raw {
            self.raw
        }
    }

    impl<'id, T: AstNode> SubRangeItem<'id> for Option<Key<'id, T>> {
        type Raw = Option<T>;

        #[inline(always)]
        fn into_raw(self) -> Self::Raw {
            self.map(Key::into_raw)
        }
    }

    pub trait RawSubRangeItem<'id>: SubRangeNode {
        type Branded: SubRangeItem<'id, Raw = Self>;

        fn brand(self) -> Self::Branded;
    }

    impl<'id, T: AstNode> RawSubRangeItem<'id> for T {
        type Branded = Key<'id, T>;

        #[inline(always)]
        fn brand(self) -> Self::Branded {
            Key::new(self)
        }
    }

    impl<'id, T: AstNode> RawSubRangeItem<'id> for Option<T> {
        type Branded = Option<Key<'id, T>>;

        #[inline(always)]
        fn brand(self) -> Self::Branded {
            self.map(Key::new)
        }
    }
}

use sealed::{RawSubRangeItem, SubRangeItem};

impl<'id, T> Key<'id, SubRange<T>> {
    /// Returns an empty sub-range valid for any AST.
    #[inline(always)]
    pub fn empty() -> Self {
        Self::new(SubRange::empty())
    }

    #[inline(always)]
    pub fn len(self) -> usize {
        self.raw.len()
    }

    #[inline(always)]
    pub fn is_empty(self) -> bool {
        self.raw.is_empty()
    }

    /// Similar to `Vec::remove(0)`.
    #[inline(always)]
    pub fn remove_first(&mut self) -> Key<'id, NodeExtraDataId<T>> {
        Key::new(self.raw.remove_first())
    }

    #[inline(always)]
    pub fn get(self, index: usize) -> Option<Key<'id, NodeExtraDataId<T>>> {
        self.raw.get(index).map(Key::new)
    }

    #[inline(always)]
    pub fn first(self) -> Option<Key<'id, NodeExtraDataId<T>>> {
        self.raw.first().map(Key::new)
    }

    #[inline(always)]
    pub fn last(self) -> Option<Key<'id, NodeExtraDataId<T>>> {
        self.raw.last().map(Key::new)
    }

    #[inline(always)]
    pub fn iter(self) -> SubRangeIterator<'id, T> {
        SubRangeIterator {
            inner: self.raw.iter(),
            _brand: Brand::new(),
        }
    }

    #[inline(always)]
    pub fn split_off(&mut self, at: usize) -> Self {
        Self::new(self.raw.split_off(at))
    }
}

impl<'id, T: RawSubRangeItem<'id>> Key<'id, SubRange<T>> {
    #[inline(always)]
    pub fn replace_slot(
        self,
        ast: &mut Ast<'_, 'id>,
        at: Key<'id, NodeExtraDataId<T>>,
        new: T::Branded,
    ) {
        self.raw
            .replace_slot(&mut ast.inner, at.raw, new.into_raw());
    }

    #[inline(always)]
    pub fn get_node(self, ast: &Ast<'_, 'id>, index: usize) -> Option<T::Branded> {
        self.raw.get_node(&ast.inner, index).map(T::brand)
    }
}

/// Iterator over branded slot indices inside a [`Key<'id, SubRange<T>>`].
pub struct SubRangeIterator<'id, T> {
    inner: RawSubRangeIterator<T>,
    _brand: Brand<'id>,
}

impl<T> Clone for SubRangeIterator<'_, T> {
    #[inline(always)]
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            _brand: Brand::new(),
        }
    }
}

impl<'id, T> Iterator for SubRangeIterator<'id, T> {
    type Item = Key<'id, NodeExtraDataId<T>>;

    #[inline(always)]
    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(Key::new)
    }

    #[inline(always)]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<'id, T> ExactSizeIterator for SubRangeIterator<'id, T> {
    #[inline(always)]
    fn len(&self) -> usize {
        self.inner.len()
    }
}

impl<'id, T> DoubleEndedIterator for SubRangeIterator<'id, T> {
    #[inline(always)]
    fn next_back(&mut self) -> Option<Self::Item> {
        self.inner.next_back().map(Key::new)
    }
}

/// Safely branded AST view tied to an invariant lifetime `'id`.
///
/// Only monotonic, type-preserving operations are exposed safely, so every
/// [`Key<'id, T>`] obtained from this AST remains valid for its entire scope.
#[repr(transparent)]
pub struct Ast<'a, 'id> {
    pub(crate) inner: crate::Ast<'a>,
    _brand: Brand<'id>,
}

impl<'a, 'id> From<Ast<'a, 'id>> for AstCtx<'a> {
    #[inline(always)]
    fn from(ast: Ast<'a, 'id>) -> Self {
        AstCtx::from(ast.inner)
    }
}

impl<'a, 'id> Ast<'a, 'id> {
    #[inline(always)]
    pub(crate) fn from_raw_in_scope(inner: crate::Ast<'a>) -> Self {
        Self {
            inner,
            _brand: Brand::new(),
        }
    }

    /// Returns the AST's root program.
    #[inline(always)]
    pub fn root_program(&self) -> Key<'id, Program> {
        Key::new(self.inner.root_program())
    }

    /// Returns the AST's root expression.
    #[inline(always)]
    pub fn root_expression(&self) -> Key<'id, Expr> {
        Key::new(self.inner.root_expression())
    }

    /// Returns the AST's root statement.
    #[inline(always)]
    pub fn root_statement(&self) -> Key<'id, Stmt> {
        Key::new(self.inner.root_statement())
    }

    #[inline]
    pub fn add_sub_range<N, I>(&mut self, iter: I) -> Key<'id, SubRange<N::Raw>>
    where
        N: SubRangeItem<'id>,
        I: IntoIterator<Item = N>,
    {
        Key::new(self.inner.add_sub_range(iter.into_iter().map(N::into_raw)))
    }

    #[inline(always)]
    pub fn get_node_in_sub_range<T: RawSubRangeItem<'id>>(
        &self,
        id: Key<'id, NodeExtraDataId<T>>,
    ) -> T::Branded {
        T::brand(self.inner.get_node_in_sub_range(id.raw))
    }

    #[inline(always)]
    pub fn allocator(&self) -> &'a Allocator {
        self.inner.allocator()
    }

    #[inline]
    pub fn create_comments_map(&self) -> ArenaHashMap<'a, u32, ArenaVec<'a, Key<'id, Comment>>> {
        let mut attached_comments =
            ArenaHashMap::with_capacity_in(self.inner.comments().len(), self.allocator());
        let allocator = self.allocator();
        for &comment in self.comments() {
            let comments = attached_comments.entry(comment.attached_to());
            let comments = comments.or_insert_with(|| ArenaVec::new_in(allocator));
            comments.push(comment);
        }
        attached_comments
    }

    #[inline(always)]
    pub fn comments(&self) -> &[Key<'id, Comment>] {
        let comments = self.inner.comments();
        // SAFETY: `Key<'id, Comment>` is `#[repr(transparent)]` over `Comment`,
        // and every comment stored in `self.inner` belongs to this AST.
        unsafe { std::slice::from_raw_parts(comments.as_ptr().cast(), comments.len()) }
    }

    #[inline]
    pub fn retarget_comments(&mut self, retarget: impl FnMut(CommentPosition, u32) -> Option<u32>) {
        self.inner.retarget_comments(retarget);
    }

    #[inline(always)]
    pub fn source_type(&self) -> SourceType {
        self.inner.source_type()
    }

    #[inline(always)]
    pub fn lang(&self) -> Lang {
        self.inner.lang()
    }

    #[inline(always)]
    pub fn is_ts(&self) -> bool {
        self.inner.is_ts()
    }

    #[inline(always)]
    pub fn is_jsx(&self) -> bool {
        self.inner.is_jsx()
    }

    #[inline(always)]
    pub fn is_module(&self) -> bool {
        self.inner.is_module()
    }

    #[inline(always)]
    pub fn source(&self) -> &'a str {
        self.inner.source()
    }

    #[inline(always)]
    pub fn add_utf8(&mut self, value: &str) -> Key<'id, AstUtf8> {
        Key::new(self.inner.add_utf8(value))
    }

    #[inline(always)]
    pub fn add_wtf8(&mut self, value: &Wtf8) -> Key<'id, AstWtf8> {
        Key::new(self.inner.add_wtf8(value))
    }

    #[inline(always)]
    pub fn get_utf8(&self, id: Key<'id, AstUtf8>) -> &'a str {
        self.inner.get_utf8(id.raw)
    }

    #[inline(always)]
    pub fn get_wtf8(&self, id: Key<'id, AstWtf8>) -> &'a Wtf8 {
        self.inner.get_wtf8(id.raw)
    }

    #[inline(always)]
    pub fn empty_utf8(&self) -> Key<'id, AstUtf8> {
        Key::new(AstUtf8::EMPTY)
    }

    #[inline(always)]
    pub fn empty_wtf8(&self) -> Key<'id, AstWtf8> {
        Key::new(AstWtf8::EMPTY)
    }

    #[inline(always)]
    pub fn node_count(&self) -> usize {
        self.inner.node_count()
    }

    #[inline(always)]
    pub fn extra_data_count(&self) -> usize {
        self.inner.extra_data_count()
    }

    /// Returns the concrete type stored at `node_id`.
    #[inline(always)]
    pub fn node_kind(&self, node_id: Key<'id, NodeId>) -> NodeKind {
        // SAFETY: `Key<'id, NodeId>` belongs to this AST and is in bounds.
        unsafe { *self.inner.nodes.kind_unchecked(node_id.raw) }
    }

    /// Returns the kind column of the node table, indexed by [`NodeId`].
    #[inline(always)]
    pub fn node_kinds(&self) -> &IndexSlice<NodeId, [NodeKind]> {
        self.inner.node_kinds()
    }

    /// Returns the source span stored for `node_id`.
    #[inline(always)]
    pub fn span(&self, node_id: Key<'id, NodeId>) -> Span {
        // SAFETY: `Key<'id, NodeId>` belongs to this AST and is in bounds.
        unsafe { *self.inner.nodes.span_unchecked(node_id.raw) }
    }
}

#[doc(hidden)]
impl<'a, 'id> Ast<'a, 'id> {
    /// Creates an empty branded AST backed by `source` and `allocator`.
    #[inline]
    pub fn new(source: &'a str, allocator: &'a Allocator, _guard: Guard<'id>) -> Self {
        // SAFETY: `_guard` pins a unique invariant `'id` and this type only
        // exposes monotonic, type-preserving safe APIs.
        Self::from_raw_in_scope(unsafe { crate::Ast::new(source, allocator) })
    }

    #[inline(always)]
    pub fn set_source_metadata(&mut self, source_type: SourceType, lang: Lang) {
        self.inner.set_source_metadata(source_type, lang);
    }

    #[inline]
    pub fn set_attached_comments(&mut self, comments: ArenaVec<'a, Key<'id, Comment>>) {
        let mut raw = ArenaVec::with_capacity_in(comments.len(), self.allocator());
        for comment in comments {
            raw.push(comment.into_raw());
        }
        self.inner.set_attached_comments(raw);
    }

    #[inline]
    pub fn clear_attached_comments(&mut self) {
        self.inner.clear_attached_comments();
    }

    #[inline(always)]
    pub fn set_root_program(&mut self, root: Key<'id, Program>) {
        self.inner.set_root_program(root.raw);
    }

    #[inline(always)]
    pub fn set_root_expression(&mut self, root: Key<'id, Expr>) {
        self.inner.set_root_expression(root.raw);
    }

    #[inline(always)]
    pub fn set_root_statement(&mut self, root: Key<'id, Stmt>) {
        self.inner.set_root_statement(root.raw);
    }

    #[inline(always)]
    pub fn reserve(&mut self, additional_nodes: usize, additional_extra_data: usize) {
        self.inner.reserve(additional_nodes, additional_extra_data);
    }
}

/// Reads a source span from a branded AST handle.
pub trait GetSpan<'id>: Copy {
    fn span(self, ast: &Ast<'_, 'id>) -> Span;

    #[inline(always)]
    fn span_lo(self, ast: &Ast<'_, 'id>) -> u32 {
        self.span(ast).start
    }

    #[inline(always)]
    fn span_hi(self, ast: &Ast<'_, 'id>) -> u32 {
        self.span(ast).end
    }
}

/// Updates a source span on a branded AST handle.
pub trait SetSpan<'id>: Copy {
    fn set_span(self, ast: &mut Ast<'_, 'id>, span: Span);
}

impl<'id, T: crate::GetSpan> GetSpan<'id> for Key<'id, T> {
    #[inline(always)]
    fn span(self, ast: &Ast<'_, 'id>) -> Span {
        self.raw.span(&ast.inner)
    }
}

impl<'id, T: GetSpan<'id>> GetSpan<'id> for Option<T> {
    #[inline(always)]
    fn span(self, ast: &Ast<'_, 'id>) -> Span {
        match self {
            Some(node) => node.span(ast),
            None => crate::DUMMY_SP,
        }
    }
}

impl<'id, T: crate::SetSpan> SetSpan<'id> for Key<'id, T> {
    #[inline(always)]
    fn set_span(self, ast: &mut Ast<'_, 'id>, span: Span) {
        self.raw.set_span(&mut ast.inner, span);
    }
}

/// Deep-clones branded handles inside the same [`Ast<'a, 'id>`].
pub trait CloneIn<'a, 'id>: Sized {
    type Cloned;

    fn clone_in(&self, ast: &mut Ast<'a, 'id>) -> Self::Cloned;
}

macro_rules! impl_clone_in_trivial {
    ($i:ident) => {
        impl<'a, 'id> CloneIn<'a, 'id> for $i {
            type Cloned = $i;

            #[inline(always)]
            fn clone_in(&self, _ast: &mut Ast<'a, 'id>) -> Self::Cloned {
                *self
            }
        }
    };
}

impl_clone_in_trivial!(Span);
impl_clone_in_trivial!(bool);
impl_clone_in_trivial!(f64);
impl_clone_in_trivial!(UnaryOperator);
impl_clone_in_trivial!(UpdateOperator);
impl_clone_in_trivial!(BinaryOperator);
impl_clone_in_trivial!(LogicalOperator);
impl_clone_in_trivial!(AssignmentOperator);
impl_clone_in_trivial!(ImportPhase);
impl_clone_in_trivial!(SourceType);
impl_clone_in_trivial!(MethodDefinitionKind);
impl_clone_in_trivial!(Accessibility);
impl_clone_in_trivial!(ClassType);
impl_clone_in_trivial!(VariableKind);
impl_clone_in_trivial!(FunctionType);
impl_clone_in_trivial!(FormalParameterKind);
impl_clone_in_trivial!(PropertyKind);
impl_clone_in_trivial!(ImportOrExportKind);
impl_clone_in_trivial!(TsTypeOperatorKind);
impl_clone_in_trivial!(TsMethodSignatureKind);
impl_clone_in_trivial!(TsModuleDeclarationKind);
impl_clone_in_trivial!(TsMappedTypeModifier);

impl<'a, 'id, T: crate::CloneIn<'a, Cloned = T>> CloneIn<'a, 'id> for Key<'id, T> {
    type Cloned = Self;

    #[inline]
    fn clone_in(&self, ast: &mut Ast<'a, 'id>) -> Self::Cloned {
        Key::new(self.raw.clone_in(&mut ast.inner))
    }
}

impl<'a, 'id, T: CloneIn<'a, 'id>> CloneIn<'a, 'id> for Option<T> {
    type Cloned = Option<T::Cloned>;

    #[inline]
    fn clone_in(&self, ast: &mut Ast<'a, 'id>) -> Self::Cloned {
        self.as_ref().map(|it| it.clone_in(ast))
    }
}

impl<'a, 'id, T: CloneIn<'a, 'id>> CloneIn<'a, 'id> for Vec<T> {
    type Cloned = Vec<T::Cloned>;

    #[inline]
    fn clone_in(&self, ast: &mut Ast<'a, 'id>) -> Self::Cloned {
        let mut cloned = Vec::with_capacity(self.len());
        for item in self {
            cloned.push(item.clone_in(ast));
        }
        cloned
    }
}

/// Shared branded AST and mutable user state passed to every [`Traverse`] hook.
pub struct TraverseCtx<'traverse, 'ast, 'id, State = ()> {
    pub state: State,
    pub ast: &'traverse Ast<'ast, 'id>,
}

impl<'traverse, 'ast, 'id, State> TraverseCtx<'traverse, 'ast, 'id, State> {
    #[inline(always)]
    pub fn new(ast: &'traverse Ast<'ast, 'id>, state: State) -> Self {
        Self { state, ast }
    }
}

/// Mutable branded AST and user state passed to every [`TraverseMut`] hook.
pub struct TraverseMutCtx<'traverse, 'ast, 'id, State = ()> {
    pub state: State,
    pub ast: &'traverse mut Ast<'ast, 'id>,
}

impl<'traverse, 'ast, 'id, State> TraverseMutCtx<'traverse, 'ast, 'id, State> {
    #[inline(always)]
    pub fn new(ast: &'traverse mut Ast<'ast, 'id>, state: State) -> Self {
        Self { state, ast }
    }
}

/// Attach replacements before visiting them, and consume local skips without
/// propagating them to the owning node. Only a stop escapes the child slot.
#[inline]
pub(crate) fn traverse_mut_slot<'a, 'id, State, N, V>(
    mut node: N,
    traverser: &mut V,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    mut attach: impl FnMut(&mut TraverseMutCtx<'_, 'a, 'id, State>, N),
) -> bool
where
    N: Copy + TraverseMutWith<'a, 'id, State>,
    V: ?Sized + TraverseMut<'a, 'id, State>,
{
    loop {
        match node.traverse_mut_with(traverser, ctx) {
            TraverseAction::Continue | TraverseAction::Skip => return false,
            TraverseAction::Stop => return true,
            TraverseAction::ReplaceContinue(replacement) => {
                attach(ctx, replacement);
                node = replacement;
            }
            TraverseAction::ReplaceSkip(replacement) => {
                attach(ctx, replacement);
                return false;
            }
            TraverseAction::ReplaceStop(replacement) => {
                attach(ctx, replacement);
                return true;
            }
        }
    }
}

impl<'a, 'id, State, N: TraverseWith<'a, 'id, State>> TraverseWith<'a, 'id, State> for Option<N> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        if let Some(child) = self {
            child.traverse_with(traverser, ctx);
        }
    }
}

impl<'a, 'id, State, R> TraverseWith<'a, 'id, State> for Key<'id, SubRange<R>>
where
    R: RawSubRangeItem<'id>,
    R::Branded: TraverseWith<'a, 'id, State>,
{
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        for slot in self.iter() {
            let child = ctx.ast.get_node_in_sub_range(slot);
            child.traverse_with(traverser, ctx);
        }
    }
}

impl<'a, 'id, State, N: TraverseMutWith<'a, 'id, State>> TraverseMutWith<'a, 'id, State>
    for Option<N>
{
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        match self {
            Some(node) => node.traverse_mut_with(traverser, ctx).map(Some),
            None => TraverseAction::Continue,
        }
    }
}

impl<'a, 'id, State, R> TraverseMutWith<'a, 'id, State> for Key<'id, SubRange<R>>
where
    R: RawSubRangeItem<'id>,
    R::Branded: Copy + TraverseMutWith<'a, 'id, State>,
{
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        for slot in self.iter() {
            if traverse_mut_slot(
                ctx.ast.get_node_in_sub_range(slot),
                traverser,
                ctx,
                |ctx, replacement| self.replace_slot(ctx.ast, slot, replacement),
            ) {
                std::hint::cold_path();
                return TraverseAction::Stop;
            }
        }
        TraverseAction::Continue
    }
}

macro_rules! dummy_visit_mut_impl {
    ($ty:ty) => {
        impl<'a, 'id, V: ?Sized + Visit<'a, 'id>> VisitWith<'a, 'id, V> for $ty {
            #[inline]
            fn visit_with(self, _visitor: &mut V) {}

            #[inline]
            fn visit_children_with(self, _visitor: &mut V) {}
        }

        impl<'a, 'id, V: ?Sized + VisitMut<'a, 'id>> VisitMutWith<'a, 'id, V> for $ty {
            #[inline]
            fn visit_mut_with(self, _visitor: &mut V) -> Option<Self> {
                None
            }

            #[inline]
            fn visit_mut_children_with(self, _visitor: &mut V) -> Option<Self> {
                None
            }
        }
    };
}

dummy_visit_mut_impl!(bool);
dummy_visit_mut_impl!(f64);
dummy_visit_mut_impl!(Span);
dummy_visit_mut_impl!(Key<'id, AstUtf8>);
dummy_visit_mut_impl!(Key<'id, AstWtf8>);
dummy_visit_mut_impl!(ImportPhase);
dummy_visit_mut_impl!(SourceType);
dummy_visit_mut_impl!(MethodDefinitionKind);
dummy_visit_mut_impl!(Accessibility);
dummy_visit_mut_impl!(ClassType);
dummy_visit_mut_impl!(BinaryOperator);
dummy_visit_mut_impl!(LogicalOperator);
dummy_visit_mut_impl!(UnaryOperator);
dummy_visit_mut_impl!(UpdateOperator);
dummy_visit_mut_impl!(AssignmentOperator);
dummy_visit_mut_impl!(VariableKind);
dummy_visit_mut_impl!(FunctionType);
dummy_visit_mut_impl!(FormalParameterKind);
dummy_visit_mut_impl!(PropertyKind);
dummy_visit_mut_impl!(ImportOrExportKind);
dummy_visit_mut_impl!(TsTypeOperatorKind);
dummy_visit_mut_impl!(TsMethodSignatureKind);
dummy_visit_mut_impl!(TsModuleDeclarationKind);
dummy_visit_mut_impl!(TsMappedTypeModifier);

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use swc_next_allocator::{Allocator, vec::ArenaVec};

    use super::*;
    use crate::{
        BinaryOperator, CallExpression, Comment, CommentKind, CommentPosition, DUMMY_SP, Expr,
        IdentifierReference, ImportDeclaration, ImportOrExportKind, NodeId, NodeKind, Span, Stmt,
        VariableKind,
    };

    fn str_lit<'a, 'id>(ast: &mut Ast<'a, 'id>, text: &str) -> Key<'id, crate::StringLiteral> {
        let value = ast.add_utf8(text);
        let raw = ast.add_utf8(&format!("\"{text}\""));
        ast.string_literal(DUMMY_SP, value.into(), raw)
    }

    fn num_expr<'a, 'id>(ast: &mut Ast<'a, 'id>, value: f64) -> Key<'id, Expr> {
        ast.expr_numeric_literal(DUMMY_SP, value, None)
    }

    fn ident_expr<'a, 'id>(ast: &mut Ast<'a, 'id>, name: &str) -> Key<'id, Expr> {
        let name = ast.add_utf8(name);
        ast.expr_identifier_reference(DUMMY_SP, name)
    }

    fn const_decl<'a, 'id>(
        ast: &mut Ast<'a, 'id>,
        name: &str,
        init: Key<'id, Expr>,
    ) -> Key<'id, Stmt> {
        let name = ast.add_utf8(name);
        let id = ast.binding_pattern_binding_identifier(DUMMY_SP, name);
        let declarator = ast.variable_declarator(DUMMY_SP, id, None, Some(init), false);
        let declarators = ast.add_sub_range([declarator]);
        ast.stmt_decl_variable_declaration(DUMMY_SP, VariableKind::Const, declarators, false)
    }

    #[test]
    fn collect_imports_and_calls() {
        #[derive(Default)]
        struct Report<'a> {
            imports: Vec<(&'a str, Vec<(&'a str, &'a str)>)>,
            member_calls: Vec<(&'a str, &'a str)>,
        }

        struct Analyzer;
        impl<'a, 'id> Traverse<'a, 'id, Report<'a>> for Analyzer {
            fn enter_import_declaration(
                &mut self,
                node: Key<'id, ImportDeclaration>,
                ctx: &mut TraverseCtx<'_, 'a, 'id, Report<'a>>,
            ) {
                let source = ctx
                    .ast
                    .get_wtf8(node.source(ctx.ast).value(ctx.ast))
                    .as_str()
                    .unwrap();
                let mut bindings = Vec::new();
                for slot in node.specifiers(ctx.ast).iter() {
                    let spec = ctx.ast.get_node_in_sub_range(slot);
                    if let ImportDeclarationSpecifierData::ImportSpecifier(s) =
                        ctx.ast.import_declaration_specifier_data(spec)
                    {
                        let imported = match ctx.ast.module_export_name_data(s.imported(ctx.ast)) {
                            ModuleExportNameData::IdentifierName(id) => {
                                ctx.ast.get_utf8(id.name(ctx.ast))
                            }
                            ModuleExportNameData::StringLiteral(lit) => {
                                ctx.ast.get_wtf8(lit.value(ctx.ast)).as_str().unwrap()
                            }
                        };
                        let local = ctx.ast.get_utf8(s.local(ctx.ast).name(ctx.ast));
                        bindings.push((imported, local));
                    }
                }
                ctx.state.imports.push((source, bindings));
            }

            fn enter_call_expression(
                &mut self,
                node: Key<'id, CallExpression>,
                ctx: &mut TraverseCtx<'_, 'a, 'id, Report<'a>>,
            ) {
                let Some(member) = node.callee(ctx.ast).as_member_expression(ctx.ast) else {
                    return;
                };
                if let (ExprData::IdentifierReference(obj), PropertyKeyData::IdentifierName(prop)) = (
                    ctx.ast.expr_data(member.object(ctx.ast)),
                    ctx.ast.property_key_data(member.property(ctx.ast)),
                ) {
                    ctx.state.member_calls.push((
                        ctx.ast.get_utf8(obj.name(ctx.ast)),
                        ctx.ast.get_utf8(prop.name(ctx.ast)),
                    ));
                }
            }
        }

        let allocator = Allocator::new();
        let mut ctx = AstCtx::new("", &allocator);
        ctx.with_mut(|ast| {
            // import { foo as bar } from "pkg";
            let foo = ast.add_utf8("foo");
            let imported = ast.module_export_name_identifier_name(DUMMY_SP, foo);
            let bar = ast.add_utf8("bar");
            let local = ast.binding_identifier(DUMMY_SP, bar);
            let spec = ast.import_declaration_specifier_import_specifier(
                DUMMY_SP,
                imported,
                local,
                ImportOrExportKind::Value,
            );
            let specs = ast.add_sub_range([spec]);
            let source = str_lit(ast, "pkg");
            let import_stmt = ast.stmt_import_declaration(
                DUMMY_SP,
                specs,
                source,
                Key::empty(),
                None,
                ImportOrExportKind::Value,
            );

            // console.log(bar, 1);
            let console = ident_expr(ast, "console");
            let log_name = ast.add_utf8("log");
            let log = ast.property_key_identifier_name(DUMMY_SP, log_name);
            let callee = ast.expr_member_expression(DUMMY_SP, console, log, false, false);
            let arg0 = ast.argument_expr_identifier_reference(DUMMY_SP, bar);
            let arg1 = ast.argument_expr_numeric_literal(DUMMY_SP, 1.0, None);
            let args = ast.add_sub_range([arg0, arg1]);
            let call = ast.expr_call_expression(DUMMY_SP, callee, None, args, false, false);
            let call_stmt = ast.stmt_expression_statement(DUMMY_SP, call);

            let body = ast.add_sub_range([import_stmt, call_stmt]);
            let program = ast.program(DUMMY_SP, Key::empty(), body, None);
            ast.set_root_program(program);
        });

        let report = ctx.with(|ast| {
            let mut tctx = TraverseCtx::new(ast, Report::default());
            ast.root_program().traverse_with(&mut Analyzer, &mut tctx);
            tctx.state
        });
        assert_eq!(report.imports, [("pkg", vec![("foo", "bar")])]);
        assert_eq!(report.member_calls, [("console", "log")]);
    }

    #[test]
    fn constant_folding() {
        struct FoldNumbers;
        impl<'a, 'id> TraverseMut<'a, 'id, usize> for FoldNumbers {
            fn exit_expr(
                &mut self,
                node: Key<'id, Expr>,
                ctx: &mut TraverseMutCtx<'_, 'a, 'id, usize>,
            ) -> TraverseAction<Key<'id, Expr>> {
                let ExprData::BinaryExpression(bin) = ctx.ast.expr_data(node) else {
                    return TraverseAction::Continue;
                };
                if bin.operator(ctx.ast) != BinaryOperator::Add {
                    return TraverseAction::Continue;
                }
                let (Some(left), Some(right)) = (
                    bin.left(ctx.ast).as_numeric_literal(ctx.ast),
                    bin.right(ctx.ast).as_numeric_literal(ctx.ast),
                ) else {
                    return TraverseAction::Continue;
                };
                let folded = left.value(ctx.ast) + right.value(ctx.ast);
                ctx.state += 1;
                TraverseAction::ReplaceSkip(num_expr(ctx.ast, folded))
            }
        }

        let allocator = Allocator::new();
        let mut ctx = AstCtx::new("", &allocator);
        ctx.with_mut(|ast| {
            // (1 + 2) + 3;
            let one = num_expr(ast, 1.0);
            let two = num_expr(ast, 2.0);
            let inner = ast.expr_binary_expression(DUMMY_SP, one, two, BinaryOperator::Add);
            let three = num_expr(ast, 3.0);
            let outer = ast.expr_binary_expression(DUMMY_SP, inner, three, BinaryOperator::Add);
            let stmt = ast.stmt_expression_statement(DUMMY_SP, outer);
            let body = ast.add_sub_range([stmt]);
            let program = ast.program(DUMMY_SP, Key::empty(), body, None);
            ast.set_root_program(program);
        });

        let folds = ctx.with_mut(|ast| {
            let program = ast.root_program();
            let mut tctx = TraverseMutCtx::new(ast, 0usize);
            let action = program.traverse_mut_with(&mut FoldNumbers, &mut tctx);
            assert_eq!(action, TraverseAction::Continue);
            tctx.state
        });
        assert_eq!(folds, 2);

        ctx.with(|ast| {
            let stmt = ast.root_program().body(ast).get_node(ast, 0).unwrap();
            let es = stmt.as_expression_statement(ast).unwrap();
            let num = es.expression(ast).as_numeric_literal(ast).unwrap();
            assert_eq!(num.value(ast), 6.0);
        });
    }

    #[test]
    fn visit_and_visit_mut_rename_identifiers() {
        struct CollectIdents<'b, 'a, 'id> {
            ast: &'b Ast<'a, 'id>,
            names: Vec<&'a str>,
        }

        impl<'a, 'id> Visit<'a, 'id> for CollectIdents<'_, 'a, 'id> {
            fn ast(&self) -> &Ast<'a, 'id> {
                self.ast
            }

            fn visit_identifier_reference(&mut self, node: Key<'id, IdentifierReference>) {
                self.names.push(self.ast.get_utf8(node.name(self.ast)));
            }
        }

        struct RenameIdent<'b, 'a, 'id> {
            ast: &'b mut Ast<'a, 'id>,
            from: &'static str,
            to: &'static str,
        }

        impl<'a, 'id> VisitMut<'a, 'id> for RenameIdent<'_, 'a, 'id> {
            fn ast(&mut self) -> &mut Ast<'a, 'id> {
                self.ast
            }

            fn visit_mut_identifier_reference(
                &mut self,
                node: Key<'id, IdentifierReference>,
            ) -> Option<Key<'id, IdentifierReference>> {
                if self.ast.get_utf8(node.name(self.ast)) == self.from {
                    let renamed = self.ast.add_utf8(self.to);
                    node.set_name(self.ast, renamed);
                }
                None
            }
        }

        let allocator = Allocator::new();
        let mut ctx = AstCtx::new("", &allocator);
        ctx.with_mut(|ast| {
            let a = ident_expr(ast, "old");
            let b = ident_expr(ast, "keep");
            let bin = ast.expr_binary_expression(DUMMY_SP, a, b, BinaryOperator::Add);
            ast.set_root_expression(bin);
        });

        ctx.with_mut(|ast| {
            let root = ast.root_expression();
            let mut renamer = RenameIdent {
                ast,
                from: "old",
                to: "new",
            };
            root.visit_mut_with(&mut renamer);
        });

        let names = ctx.with(|ast| {
            let mut collector = CollectIdents {
                ast,
                names: Vec::new(),
            };
            ast.root_expression().visit_with(&mut collector);
            collector.names
        });
        assert_eq!(names, ["new", "keep"]);
    }

    #[test]
    fn rewrite_statements_and_clone() {
        let allocator = Allocator::new();
        let mut ctx = AstCtx::new("", &allocator);

        ctx.with_mut(|ast| {
            // const a = [1, , null]; ;
            let one = ast.argument_expr_numeric_literal(DUMMY_SP, 1.0, None);
            let null = ast.argument_expr_null_literal(DUMMY_SP);
            let elements = ast.add_sub_range([Some(one), None, Some(null)]);
            let arr = ast.expr_array_expression(DUMMY_SP, elements);
            let decl = const_decl(ast, "a", arr);
            let empty = ast.stmt_empty_statement(DUMMY_SP);
            let body = ast.add_sub_range([decl, empty]);
            let program = ast.program(DUMMY_SP, Key::empty(), body, None);
            ast.set_root_program(program);
        });

        // Codemod: add "use strict", drop empty statements, fill array hole in place,
        // and duplicate the const declaration under a new binding name.
        ctx.with_mut(|ast| {
            let program = ast.root_program();

            let use_strict_lit = str_lit(ast, "use strict");
            let use_strict = ast.add_utf8("use strict");
            let directive = ast.directive(DUMMY_SP, use_strict_lit, use_strict);
            let directives = ast.add_sub_range([directive]);
            program.set_directives(ast, directives);

            let mut next_body = Vec::new();
            for slot in program.body(ast).iter() {
                let stmt = ast.get_node_in_sub_range(slot);
                if stmt.is_empty_statement(ast) {
                    continue;
                }
                if let StmtData::Declaration(decl) = ast.stmt_data(stmt)
                    && let DeclData::VariableDeclaration(var) = ast.decl_data(decl)
                {
                    let declarator = var.declarators(ast).get_node(ast, 0).unwrap();
                    if let Some(arr) = declarator
                        .init(ast)
                        .and_then(|init| init.as_array_expression(ast))
                    {
                        let elements = arr.elements(ast);
                        let hole = elements.get(1).unwrap();
                        let fill = ast.argument_expr_numeric_literal(DUMMY_SP, 2.0, None);
                        elements.replace_slot(ast, hole, Some(fill));
                    }

                    let cloned = stmt.clone_in(ast);
                    cloned.set_span(ast, Span::new(10, 20));
                    let cloned_var = cloned
                        .as_declaration(ast)
                        .unwrap()
                        .as_variable_declaration(ast)
                        .unwrap();
                    let cloned_id = cloned_var
                        .declarators(ast)
                        .get_node(ast, 0)
                        .unwrap()
                        .id(ast)
                        .as_binding_identifier(ast)
                        .unwrap();
                    let b = ast.add_utf8("b");
                    cloned_id.set_name(ast, b);
                    next_body.push(stmt);
                    next_body.push(cloned);
                    continue;
                }
                next_body.push(stmt);
            }
            let new_body = ast.add_sub_range(next_body);
            program.set_body(ast, new_body);
        });

        ctx.with(|ast| {
            let program = ast.root_program();
            assert_eq!(program.directives(ast).len(), 1);
            assert_eq!(
                ast.get_utf8(program.directives(ast).get_node(ast, 0).unwrap().value(ast)),
                "use strict"
            );

            let stmts: Vec<_> = program
                .body(ast)
                .iter()
                .map(|slot| ast.get_node_in_sub_range(slot))
                .collect();
            assert_eq!(stmts.len(), 2);
            assert_eq!(stmts[1].span(ast), Span::new(10, 20));

            let names: Vec<_> = stmts
                .iter()
                .map(|&s| {
                    let var = s
                        .as_declaration(ast)
                        .unwrap()
                        .as_variable_declaration(ast)
                        .unwrap();
                    let id = var
                        .declarators(ast)
                        .get_node(ast, 0)
                        .unwrap()
                        .id(ast)
                        .as_binding_identifier(ast)
                        .unwrap();
                    ast.get_utf8(id.name(ast))
                })
                .collect();
            assert_eq!(names, ["a", "b"]);

            let first_arr = stmts[0]
                .as_declaration(ast)
                .unwrap()
                .as_variable_declaration(ast)
                .unwrap()
                .declarators(ast)
                .get_node(ast, 0)
                .unwrap()
                .init(ast)
                .unwrap()
                .as_array_expression(ast)
                .unwrap();
            let second_elem = first_arr.elements(ast).get_node(ast, 1).unwrap().unwrap();
            let ArgumentData::Expr(expr) = ast.argument_data(second_elem) else {
                panic!("expected expression element");
            };
            assert_eq!(expr.as_numeric_literal(ast).unwrap().value(ast), 2.0);
        });
    }

    #[test]
    fn multi_ast_guard_and_side_table() {
        let allocator = Allocator::new();

        // Build source AST using flat `guard!` scope without closures.
        guard!(g_src);
        let mut src_ast = Ast::new("// hi", &allocator, g_src);
        let big_raw = src_ast.add_utf8("0x10_00");
        let big = src_ast.expr_big_int_literal(Span::new(0, 7), big_raw);
        let x = ident_expr(&mut src_ast, "x");
        let expr = src_ast.expr_binary_expression(Span::new(0, 11), x, big, BinaryOperator::Add);
        src_ast.set_root_expression(expr);

        let mut comments = ArenaVec::new_in(&allocator);
        comments.push(Key::new(Comment {
            span: Span::new(0, 5),
            kind: CommentKind::Line,
            position: CommentPosition::Leading,
            attached_to: 0,
        }));
        src_ast.set_attached_comments(comments);
        src_ast.retarget_comments(|_, offset| Some(offset + 2));

        let src_ctx = AstCtx::from(src_ast);

        // Open source and destination ASTs side-by-side and copy value data across them,
        // while indexing per-node metadata in a side table keyed by raw `NodeId`.
        let dst_ctx = AstCtx::new("", &allocator);
        guard!(g_read);
        guard!(g_dst);
        let src = src_ctx.borrow(g_read);
        let mut dst = dst_ctx.open(g_dst);

        let mut labels: HashMap<NodeId, &str> = HashMap::new();
        let src_bin = src.root_expression().as_binary_expression(src).unwrap();
        let src_ident = src_bin.left(src).as_identifier_reference(src).unwrap();
        let src_big = src_bin.right(src).as_big_int_literal(src).unwrap();
        assert_eq!(src_big.value(src), Some(0x1000u32.into()));
        assert_eq!(src.comments()[0].attached_to(), 2);
        assert_eq!(src.get_utf8(src.comments()[0].value(src)), " hi");

        let copied_name = src.get_utf8(src_ident.name(src));
        let dst_ident = ident_expr(&mut dst, copied_name);
        dst.set_root_expression(dst_ident);
        labels.insert(dst_ident.node_id().into_raw(), "copied_from_src");

        assert_eq!(
            dst.node_kind(dst.root_expression().node_id()),
            NodeKind::IdentifierReference
        );
        assert!(matches!(
            dst.kind_data(dst.root_expression().node_id()),
            NodeKindData::IdentifierReference(_)
        ));
        assert_eq!(
            labels.get(&dst.root_expression().node_id().into_raw()),
            Some(&"copied_from_src")
        );
    }
}
