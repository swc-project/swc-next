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
    pub fn create_comments_map<'b>(
        &'b self,
    ) -> ArenaHashMap<'b, u32, ArenaVec<'b, Key<'id, Comment>>> {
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
    pub fn set_attached_comments(
        &mut self,
        comments: impl IntoIterator<Item = Key<'id, Comment>>,
    ) {
        let iter = comments.into_iter();
        let mut raw = ArenaVec::with_capacity_in(iter.size_hint().0, self.allocator());
        for comment in iter {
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
