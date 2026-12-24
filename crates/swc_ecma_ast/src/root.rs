use crate::{
    Ast, AstNode, Expr, FormalParameters, NodeKindData, Program, Stmt, TsTypeParameterDeclaration,
};

impl<B> Ast<'_, B> {
    /// Returns the AST's root program.
    ///
    /// # Panics
    ///
    /// Panics if the AST has no root or its root is not a program.
    #[inline]
    pub fn root_program(&self) -> Program<B> {
        match self.kind_data(self.root_node_id()) {
            NodeKindData::Program(root) => root,
            _ => panic!("AST root is not a program"),
        }
    }

    /// Returns the AST's root expression.
    ///
    /// # Panics
    ///
    /// Panics if the AST has no root or its root is not an expression.
    #[inline]
    pub fn root_expression(&self) -> Expr<B> {
        let root = self.root_node_id();
        assert!(
            self.node_kind(root).is_expr(),
            "AST root is not an expression"
        );
        // SAFETY: The node kind was checked above.
        unsafe { Expr::from_node_id_unchecked(root) }
    }

    /// Returns the AST's root statement.
    ///
    /// # Panics
    ///
    /// Panics if the AST has no root or its root is not a statement.
    #[inline]
    pub fn root_statement(&self) -> Stmt<B> {
        let root = self.root_node_id();
        assert!(
            self.node_kind(root).is_stmt(),
            "AST root is not a statement"
        );
        // SAFETY: The node kind was checked above.
        unsafe { Stmt::from_node_id_unchecked(root) }
    }

    /// Returns the AST's root parameter list.
    ///
    /// # Panics
    ///
    /// Panics if the AST has no root or its root is not a parameter list.
    #[inline]
    pub fn root_parameters(&self) -> FormalParameters<B> {
        match self.kind_data(self.root_node_id()) {
            NodeKindData::FormalParameters(root) => root,
            _ => panic!("AST root is not a parameter list"),
        }
    }

    /// Returns the AST's root type parameter list.
    ///
    /// # Panics
    ///
    /// Panics if the AST has no root or its root is not a type parameter list.
    #[inline]
    pub fn root_type_parameters(&self) -> TsTypeParameterDeclaration<B> {
        match self.kind_data(self.root_node_id()) {
            NodeKindData::TsTypeParameterDeclaration(root) => root,
            _ => panic!("AST root is not a type parameter list"),
        }
    }
}

#[doc(hidden)]
impl<B> Ast<'_, B> {
    /// Sets a program as the AST root.
    #[inline]
    pub fn set_root_program(&mut self, root: Program<B>) {
        self.set_root_node_id(root.node_id());
    }

    /// Sets an expression as the AST root.
    #[inline]
    pub fn set_root_expression(&mut self, root: Expr<B>) {
        self.set_root_node_id(root.node_id());
    }

    /// Sets a statement as the AST root.
    #[inline]
    pub fn set_root_statement(&mut self, root: Stmt<B>) {
        self.set_root_node_id(root.node_id());
    }

    /// Sets a parameter list as the AST root.
    #[inline]
    pub fn set_root_parameters(&mut self, root: FormalParameters<B>) {
        self.set_root_node_id(root.node_id());
    }

    /// Sets a type parameter list as the AST root.
    #[inline]
    pub fn set_root_type_parameters(&mut self, root: TsTypeParameterDeclaration<B>) {
        self.set_root_node_id(root.node_id());
    }
}
