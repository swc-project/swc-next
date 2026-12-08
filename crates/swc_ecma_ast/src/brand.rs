//! Zero-cost lifetime branding for safe AST access.
//!
//! AST handles (`Ast<'a, B>`, `NodeId<B>`, `Expr<B>`, `AstUtf8<B>`,
//! `AstWtf8<B>`, and `SubRange<T>`) are parameterized by an invariant brand
//! `B` that defaults to `Brand<'static>` for the raw `unsafe` API.
//!
//! Enter a safely branded scope through [`crate::AstCtx::with`],
//! [`crate::AstCtx::with_mut`], or [`guard!`] with [`crate::AstCtx::borrow`] /
//! [`crate::AstCtx::borrow_mut`].
//!
//! ```
//! use swc_next_allocator::Allocator;
//! use swc_next_ecma_ast::{AstCtx, DUMMY_SP, brand};
//!
//! let alloc = Allocator::new();
//! let mut ctx = AstCtx::new("", &alloc);
//! ctx.with_mut(|ast| {
//!     let stmt = ast.stmt_empty_statement(DUMMY_SP);
//!     ast.set_root_statement(stmt);
//! });
//! brand::guard!(g);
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
//! use swc_next_ecma_ast::{AstCtx, brand};
//!
//! let alloc = Allocator::new();
//! let a = AstCtx::new("", &alloc);
//! let b = AstCtx::new("", &alloc);
//! brand::guard!(ga);
//! brand::guard!(gb);
//! let ast_a = a.borrow(ga);
//! let ast_b = b.borrow(gb);
//! let p = ast_a.root_program();
//! let _ = p.body(ast_b);
//! ```
//!
//! Raw-only operations (`truncate`, `set_attached_comments`, `set_data`, and
//! `replace_data`) are restricted to `Ast<'_, Brand<'static>>` and cannot be
//! called inside a branded scope:
//!
//! ```compile_fail,E0599
//! use swc_next_allocator::Allocator;
//! use swc_next_ecma_ast::AstCtx;
//!
//! let alloc = Allocator::new();
//! let mut ctx = AstCtx::new("", &alloc);
//! ctx.with_mut(|ast| unsafe {
//!     ast.truncate(0, 0);
//! });
//! ```
//!
//! ```compile_fail,E0599
//! use swc_next_allocator::{Allocator, vec::ArenaVec};
//! use swc_next_ecma_ast::AstCtx;
//!
//! let alloc = Allocator::new();
//! let mut ctx = AstCtx::new("", &alloc);
//! ctx.with_mut(|ast| {
//!     ast.set_attached_comments(ArenaVec::new_in(&alloc));
//! });
//! ```
//!
//! ```compile_fail,E0599
//! use swc_next_allocator::Allocator;
//! use swc_next_ecma_ast::{AstCtx, AstNode, DUMMY_SP};
//!
//! let alloc = Allocator::new();
//! let mut ctx = AstCtx::new("", &alloc);
//! ctx.with_mut(|ast| {
//!     let a = ast.stmt_empty_statement(DUMMY_SP);
//!     let b = ast.stmt_empty_statement(DUMMY_SP);
//!     unsafe { ast.set_data(a.node_id().into_raw(), b.node_id().into_raw()) };
//! });
//! ```
//!
//! ```compile_fail,E0599
//! use swc_next_allocator::Allocator;
//! use swc_next_ecma_ast::{AstCtx, DUMMY_SP};
//!
//! let alloc = Allocator::new();
//! let mut ctx = AstCtx::new("", &alloc);
//! ctx.with_mut(|ast| {
//!     let a = ast.stmt_empty_statement(DUMMY_SP);
//!     let b = ast.stmt_empty_statement(DUMMY_SP);
//!     unsafe { ast.replace_data(a, b) };
//! });
//! ```

use std::marker::PhantomData;

/// Zero-sized invariant lifetime brand identifying a single AST instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Brand<'id>(PhantomData<fn(&'id ()) -> &'id ()>);

/// Linear token granting a unique invariant lifetime brand `'id`.
///
/// Create one on the stack with [`guard!`], then pass it to
/// [`crate::AstCtx::borrow`] or [`crate::AstCtx::borrow_mut`].
pub struct Guard<'id>(Brand<'id>);

#[doc(hidden)]
pub mod __private {
    use std::marker::PhantomData;

    use super::{Brand, Guard};

    /// Stack anchor used by [`crate::brand::guard!`] to pin a unique lifetime brand.
    pub struct Anchor(());

    impl Drop for Anchor {
        #[inline(always)]
        fn drop(&mut self) {}
    }

    /// Drops before its [`Anchor`], pinning `'id` between the two drop points so
    /// distinct [`crate::brand::guard!`] invocations cannot unify their brands.
    pub struct DropGuard<'id> {
        _anchor: &'id Anchor,
        _brand: Brand<'id>,
    }

    impl Drop for DropGuard<'_> {
        #[inline(always)]
        fn drop(&mut self) {}
    }

    #[inline(always)]
    pub const fn new_anchor() -> Anchor {
        Anchor(())
    }

    /// Creates a pinned `(DropGuard, Guard)` pair bound to `anchor`.
    ///
    /// # Safety
    ///
    /// Must only be called by [`crate::brand::guard!`], where both `anchor` and
    /// the returned `DropGuard` remain unnameable local bindings dropped in
    /// reverse declaration order at the end of their enclosing block.
    #[inline(always)]
    pub unsafe fn new_guard<'id>(anchor: &'id Anchor) -> (DropGuard<'id>, Guard<'id>) {
        (
            DropGuard {
                _anchor: anchor,
                _brand: Brand(PhantomData),
            },
            Guard(Brand(PhantomData)),
        )
    }
}

/// Creates a unique [`Guard<'id>`] bound to the current lexical scope.
///
/// Each invocation introduces a distinct invariant lifetime `'id`, preventing
/// handles from different ASTs from being mixed at compile time.
#[macro_export]
#[doc(hidden)]
macro_rules! __brand_guard {
    ($name:ident) => {
        let anchor = $crate::brand::__private::new_anchor();
        // SAFETY: Both `anchor` and `_drop_guard` are hygienic bindings that
        // cannot be moved, dropped early, or reused; `_drop_guard` always
        // drops immediately before `anchor`.
        let (_drop_guard, $name) = unsafe { $crate::brand::__private::new_guard(&anchor) };
    };
}

#[doc(inline)]
pub use crate::__brand_guard as guard;
