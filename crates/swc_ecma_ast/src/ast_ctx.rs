use swc_next_allocator::Allocator;

use crate::{
    Ast, Comment, Expr, Lang, Program, SourceType, Stmt,
    brand::{Brand, Guard},
};

/// Owns an AST behind an explicit unsafe access boundary.
///
/// Root handles and metadata can be read safely. Accessing node-specific data
/// still requires an unsafe borrow of the underlying [`Ast`].
///
/// Use [`ast()`](Self::ast) for custom inspection and
/// [`ast_mut()`](Self::ast_mut) for custom edits. The safety requirements on
/// [`Ast`] apply to every subsequent use of the returned AST and its handles,
/// including calls to safe methods. A handle obtained before an edit may no
/// longer be valid afterward.
///
/// This type does not provide interior mutability. Mutable access requires an
/// exclusive borrow of the context.
pub struct AstCtx<'a> {
    ast: Ast<'a>,
}

impl<'a> AstCtx<'a> {
    /// Creates an empty AST backed by `source` and `allocator`.
    pub fn new(source: &'a str, allocator: &'a Allocator) -> Self {
        // SAFETY: The AST remains private until an unsafe accessor is used.
        Self {
            ast: unsafe { Ast::new(source, allocator) },
        }
    }

    /// Returns the AST's root program.
    ///
    /// # Panics
    ///
    /// Panics if the AST has no root or its root is not a program.
    #[inline]
    pub fn root_program(&self) -> Program {
        self.ast.root_program()
    }

    /// Returns the AST's root expression.
    ///
    /// # Panics
    ///
    /// Panics if the AST has no root or its root is not an expression.
    #[inline]
    pub fn root_expression(&self) -> Expr {
        self.ast.root_expression()
    }

    /// Returns the AST's root statement.
    ///
    /// # Panics
    ///
    /// Panics if the AST has no root or its root is not a statement.
    #[inline]
    pub fn root_statement(&self) -> Stmt {
        self.ast.root_statement()
    }

    /// Returns the original source text.
    pub fn source(&self) -> &'a str {
        self.ast.source()
    }

    /// Returns the source's parsing mode.
    pub fn source_type(&self) -> SourceType {
        self.ast.source_type()
    }

    /// Returns the source language.
    pub fn lang(&self) -> Lang {
        self.ast.lang()
    }

    /// Returns whether the source language includes TypeScript.
    pub fn is_ts(&self) -> bool {
        self.ast.is_ts()
    }

    /// Returns whether the source language includes JSX.
    pub fn is_jsx(&self) -> bool {
        self.ast.is_jsx()
    }

    /// Returns whether the AST is a module.
    pub fn is_module(&self) -> bool {
        self.ast.is_module()
    }

    /// Returns attached comments in source order.
    pub fn comments(&self) -> &[Comment] {
        self.ast.comments()
    }

    /// Returns the number of stored nodes.
    pub fn node_count(&self) -> usize {
        self.ast.node_count()
    }

    /// Returns the number of four-byte out-of-line storage units.
    pub fn extra_data_count(&self) -> usize {
        self.ast.extra_data_count()
    }

    /// Borrows the underlying AST.
    ///
    /// # Safety
    ///
    /// The caller must uphold the handle invariants documented on [`Ast`] for
    /// all uses of the returned reference and any handles obtained through it.
    /// In particular, handles from different ASTs must not be mixed, and handles
    /// invalidated by mutation must not be reused, even if their indices are
    /// allocated again.
    #[inline]
    pub unsafe fn ast(&self) -> &Ast<'a> {
        &self.ast
    }

    /// Mutably borrows the underlying AST.
    ///
    /// # Safety
    ///
    /// The caller must uphold the handle invariants documented on [`Ast`] for
    /// all uses of the returned reference and its handles. All mutations must
    /// preserve those invariants for subsequent accesses, including after a
    /// panic unwinds. An AST must not acquire handles from another AST.
    #[inline]
    pub unsafe fn ast_mut(&mut self) -> &mut Ast<'a> {
        &mut self.ast
    }

    /// Consumes the ctx and returns its underlying AST.
    ///
    /// # Safety
    ///
    /// The caller must uphold the handle invariants documented on [`Ast`]
    /// throughout all subsequent uses of the returned AST and its handles.
    #[inline]
    pub unsafe fn into_ast(self) -> Ast<'a> {
        self.ast
    }

    /// Runs `f` with a safely branded, immutable view of the AST.
    #[inline]
    pub fn with<R>(&self, f: impl for<'id> FnOnce(&Ast<'a, Brand<'id>>) -> R) -> R {
        // SAFETY: `Ast<'a, B>` is `#[repr(C)]` with a zero-sized `PhantomData` brand,
        // so `Ast<'a, Brand<'static>>` and `Ast<'a, Brand<'id>>` have identical layout;
        // `'id` is fresh and invariant for this invocation.
        let ast = unsafe { &*(&raw const self.ast).cast::<Ast<'a, Brand<'_>>>() };
        f(ast)
    }

    /// Runs `f` with a safely branded, mutable view of the AST.
    #[inline]
    pub fn with_mut<R>(&mut self, f: impl for<'id> FnOnce(&mut Ast<'a, Brand<'id>>) -> R) -> R {
        // SAFETY: `Ast<'a, B>` is `#[repr(C)]` with a zero-sized `PhantomData` brand,
        // so `Ast<'a, Brand<'static>>` and `Ast<'a, Brand<'id>>` have identical layout;
        // `'id` is fresh and invariant, and `&mut self` guarantees exclusive access.
        let ast = unsafe { &mut *(&raw mut self.ast).cast::<Ast<'a, Brand<'_>>>() };
        f(ast)
    }

    /// Borrows a safely branded, immutable view of the AST tied to `guard`.
    #[inline]
    pub fn borrow<'b, 'id>(&'b self, _guard: Guard<'id>) -> &'b Ast<'a, Brand<'id>> {
        // SAFETY: `guard` is linearly consumed and pins a unique invariant `'id`;
        // `Ast<'a, B>` is `#[repr(C)]`, so `Brand<'static>` and `Brand<'id>` have identical layout.
        unsafe { &*(&raw const self.ast).cast::<Ast<'a, Brand<'id>>>() }
    }

    /// Mutably borrows a safely branded view of the AST tied to `guard`.
    #[inline]
    pub fn borrow_mut<'b, 'id>(&'b mut self, _guard: Guard<'id>) -> &'b mut Ast<'a, Brand<'id>> {
        // SAFETY: `guard` is linearly consumed, pins a unique invariant `'id`,
        // `&mut self` guarantees exclusive access, and `Ast<'a, B>` is `#[repr(C)]`.
        unsafe { &mut *(&raw mut self.ast).cast::<Ast<'a, Brand<'id>>>() }
    }

    /// Converts this context into a safely branded owned AST tied to `guard`.
    #[inline]
    pub fn open<'id>(self, _guard: Guard<'id>) -> Ast<'a, Brand<'id>> {
        self.ast.rebrand()
    }
}

impl<'a, B> From<Ast<'a, B>> for AstCtx<'a> {
    #[inline]
    fn from(ast: Ast<'a, B>) -> Self {
        Self { ast: ast.rebrand() }
    }
}
