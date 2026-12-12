//! Unused variable and class extraction and declaration splitting (`unused`).
//!
//! Removes unused bindings while preserving side effects of their initializers,
//! class heritage, and static blocks.
//!
//! ```js
//! // Before
//! function f() { var a = sideEffect(), b = 1; return b; }
//!
//! // After
//! function f() { var b = (sideEffect(), 1); return b; }
//! ```

use swc_next_ecma_ast::{
    Ast, Class, GetSpan, NodeId, NodeKind, NodeKindData, Stmt, SubRange, VariableDeclaration,
    VariableDeclarator, VariableKind,
};

use super::{Compressor, effects, primitive_initializer, statements, value::Value};

impl Compressor {
    #[inline]
    pub(super) fn insert_extracted(&mut self, id: NodeId) {
        if self.extracted.insert(id) {
            self.extracted_len += 1;
        }
    }

    #[inline]
    pub(super) fn remove_extracted(&mut self, id: NodeId) -> bool {
        if self.extracted.remove(id) {
            self.extracted_len -= 1;
            true
        } else {
            false
        }
    }

    pub(super) fn removable(&self, ast: &Ast<'_>, declarator: VariableDeclarator) -> bool {
        let NodeKindData::BindingIdentifier(binding) = ast.kind_data(declarator.id(ast).node_id())
        else {
            return false;
        };
        let binding = binding.node_id();
        if self.candidates.constant_bindings.contains(binding) {
            return true;
        }
        if !self.candidates.unused.contains(binding) {
            return false;
        }
        self.unused_declarator_is_removable(ast, declarator)
    }

    #[cold]
    #[inline(never)]
    fn unused_declarator_is_removable(
        &self,
        ast: &Ast<'_>,
        declarator: VariableDeclarator,
    ) -> bool {
        declarator.init(ast).is_none_or(|expr| {
            // The analysis treats the reads that are replaced with
            // constants as constants too, and drops the reads of
            // local bindings that cannot throw; see
            // `Reduction::container`.
            let pure = |node: NodeId| {
                self.candidates.replaced.contains(node) || self.candidates.pure_reads.contains(node)
            };
            !effects::may_have_side_effects_with(ast, expr, &pure)
        })
    }

    /// Whether `declarator` binds an unused name with an initializer that
    /// can have side effects, which `removable` keeps. An initializer that
    /// takes its name from the binding keeps it when `keep_fn_names` or
    /// `keep_class_names` keeps the name, as the class in
    /// `let A = class { static { f(this.name) } }`.
    pub(super) fn extractable(&self, ast: &Ast<'_>, declarator: VariableDeclarator) -> bool {
        let NodeKindData::BindingIdentifier(binding) = ast.kind_data(declarator.id(ast).node_id())
        else {
            return false;
        };
        let binding = binding.node_id();
        self.candidates.unused.contains(binding)
            && !self.candidates.constant_bindings.contains(binding)
            && declarator.init(ast).is_some_and(|init| {
                !crate::mangle::takes_name(
                    ast,
                    init,
                    self.options.keep_fn_names,
                    self.options.keep_class_names,
                )
            })
            && !self.unused_declarator_is_removable(ast, declarator)
    }

    /// Records the declarators of a declaration statement that
    /// `extract_unused` replaces with the side effects of their initializers.
    /// The side effects move into the initializer of the next declarator
    /// that is kept, or into an expression statement when no declarator is
    /// kept. The declarators that no kept initializer follows in a
    /// declaration that keeps others are recorded in `trailing` instead,
    /// which splits the declaration; see `split_declaration`.
    /// The analysis removes the reads in the parts of the initializers that
    /// the side effects leave out, so each recorded declarator must be
    /// replaced.
    ///
    /// The side effects do not move into the initializer of a kept
    /// declarator past a kept `let` declarator without an initializer,
    /// which would initialize its binding before them, or into an
    /// initializer that gives its name to an anonymous function or class
    /// whose name `keep_fn_names` or `keep_class_names` keeps, as in
    /// `let a = function () {}`.
    pub(super) fn mark_extracted(
        &mut self,
        ast: &Ast<'_>,
        kind: VariableKind,
        declarators: SubRange<VariableDeclarator>,
    ) {
        if !declarators.iter().any(|id| {
            let declarator = ast.get_node_in_sub_range(id);
            matches!(
                ast.kind_data(declarator.id(ast).node_id()),
                NodeKindData::BindingIdentifier(binding)
                    if self.candidates.unused.contains(binding.node_id())
            ) && declarator.init(ast).is_some()
        }) {
            return;
        }
        let declarators: Vec<_> = declarators
            .iter()
            .map(|id| ast.get_node_in_sub_range(id))
            .collect();
        let extractable: Vec<_> = declarators
            .iter()
            .map(|declarator| self.extractable(ast, *declarator))
            .collect();
        if !extractable.contains(&true) {
            return;
        }
        let all = declarators
            .iter()
            .zip(&extractable)
            .all(|(declarator, extractable)| *extractable || self.removable(ast, *declarator));
        let lexical = kind != VariableKind::Var;
        let (functions, classes) = (self.options.keep_fn_names, self.options.keep_class_names);
        // Whether a kept initializer that can take the side effects follows.
        let mut followed = all;
        for (declarator, extractable) in declarators.iter().zip(extractable).rev() {
            if extractable {
                if followed {
                    self.insert_extracted(declarator.node_id());
                } else {
                    self.trailing.insert(declarator.node_id());
                }
            } else if !self.removable(ast, *declarator) {
                match declarator.init(ast) {
                    Some(init) => {
                        followed = !crate::mangle::takes_name(ast, init, functions, classes);
                    }
                    None if lexical => followed = false,
                    None => {}
                }
            }
        }
    }

    /// Splits the declarations in `list` at the declarators in `trailing`;
    /// see `split_declaration`. Values moved into later reads before the
    /// list is compressed, so a declaration can have lost the declarators
    /// that it kept.
    pub(super) fn split_trailing(
        &mut self,
        ast: &mut Ast<'_>,
        list: SubRange<Stmt>,
    ) -> Option<SubRange<Stmt>> {
        if self.trailing.is_empty()
            || !list.iter().any(|id| {
                let statement = ast.get_node_in_sub_range(id);
                let NodeKindData::VariableDeclaration(declaration) =
                    ast.kind_data(statement.node_id())
                else {
                    return false;
                };
                declaration.declarators(ast).iter().any(|declarator_id| {
                    self.trailing
                        .contains(&ast.get_node_in_sub_range(declarator_id).node_id())
                })
            })
        {
            return None;
        }
        let statements: Vec<Stmt> = list
            .iter()
            .map(|id| ast.get_node_in_sub_range(id))
            .collect();
        let mut result = Vec::with_capacity(statements.len());
        let mut changed = false;
        for statement in statements {
            if let NodeKindData::VariableDeclaration(declaration) =
                ast.kind_data(statement.node_id())
                && let Some(split) = self.split_declaration(ast, statement, declaration)
            {
                changed = true;
                result.extend(split);
                continue;
            }
            result.push(statement);
        }
        changed.then(|| ast.add_sub_range(result))
    }

    /// Replaces the declarators of `declaration`, the declaration of
    /// `statement`, that are in `trailing` with expression statements of
    /// their side effects, between declarations of the declarators before
    /// and after them, as in `let a = 1, b = f(), c` to `let a = 1; f();
    /// let c`. So the side effects run before the later declarators are
    /// initialized. `statement` holds the first kept declarators, and a
    /// declaration that keeps none is removed. Returns the statements that
    /// replace `statement`, or `None` when no declarator is in `trailing`.
    pub(super) fn split_declaration(
        &mut self,
        ast: &mut Ast<'_>,
        statement: Stmt,
        declaration: VariableDeclaration,
    ) -> Option<Vec<Stmt>> {
        let range = declaration.declarators(ast);
        if !range.iter().any(|id| {
            self.trailing
                .contains(&ast.get_node_in_sub_range(id).node_id())
        }) {
            return None;
        }
        let declarators: Vec<_> = range
            .iter()
            .map(|id| ast.get_node_in_sub_range(id))
            .collect();
        let span = statement.span(ast);
        let kind = declaration.kind(ast);
        let lexical = kind != VariableKind::Var;
        let mut result = Vec::new();
        let mut kept = Vec::new();
        let mut effects = Vec::new();
        let mut reused = false;
        for declarator in declarators.into_iter().map(Some).chain([None]) {
            if let Some(declarator) = declarator
                && self.trailing.remove(&declarator.node_id())
            {
                let init = declarator.init(ast).unwrap();
                let init = if self.options.side_effects {
                    self.drop_value(ast, init)
                } else {
                    Some(init)
                };
                effects.extend(init);
                continue;
            }
            // A `var` declarator without an initializer runs no code.
            if declarator.is_none_or(|declarator| {
                !effects.is_empty() && (lexical || declarator.init(ast).is_some())
            }) {
                if !kept.is_empty() {
                    let declarators = ast.add_sub_range(std::mem::take(&mut kept));
                    if reused {
                        result.push(ast.stmt_decl_variable_declaration(
                            span,
                            kind,
                            declarators,
                            false,
                        ));
                    } else {
                        declaration.set_declarators(ast, declarators);
                        result.push(statement);
                        reused = true;
                    }
                }
                if !effects.is_empty() {
                    let expression = statements::sequence(ast, &effects);
                    result.push(ast.stmt_expression_statement(span, expression));
                    effects.clear();
                }
            }
            kept.extend(declarator);
        }
        if !reused {
            // A removed declaration cannot declare the `var` names of the
            // function; see `vars::declare`.
            let declarators = ast.add_sub_range(kept);
            declaration.set_declarators(ast, declarators);
            if let Some(Some(scope)) = self.var_scopes.last_mut()
                && scope.target == Some(declaration)
            {
                scope.target = None;
            }
        }
        Some(result)
    }

    /// Replaces the declarators that `mark_extracted` recorded with the side
    /// effects of their initializers, after the initializers are compressed.
    /// Returns the expression statement or empty statement that replaces a
    /// declaration without kept declarators.
    #[cold]
    #[inline(never)]
    pub(super) fn extract_unused_var(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        declaration: VariableDeclaration,
    ) -> Option<Stmt> {
        if self.extracted_len == 0 && self.trailing.is_empty() {
            return None;
        }
        let range = declaration.declarators(ast);
        if !range.iter().any(|id| {
            let id = ast.get_node_in_sub_range(id).node_id();
            (self.extracted_len != 0 && self.extracted.contains(id))
                || (!self.trailing.is_empty() && self.trailing.contains(&id))
        }) {
            return None;
        }
        let declarators: Vec<_> = range
            .iter()
            .map(|id| ast.get_node_in_sub_range(id))
            .collect();
        let is_let = declaration.kind(ast) == VariableKind::Let;
        let mut effects = Vec::new();
        let mut kept = Vec::with_capacity(declarators.len());
        for declarator in declarators {
            if self.extracted_len != 0 && self.remove_extracted(declarator.node_id()) {
                let init = declarator.init(ast).unwrap();
                let init = if self.options.side_effects {
                    self.drop_value(ast, init)
                } else {
                    Some(init)
                };
                effects.extend(init);
                continue;
            }
            if let Some(init) = declarator.init(ast) {
                if !effects.is_empty() {
                    effects.push(init);
                    let init = statements::sequence(ast, &effects);
                    declarator.set_init(ast, Some(init));
                    effects.clear();
                } else if is_let
                    && self.options.side_effects
                    && !self.trailing.contains(&declarator.node_id())
                    && ast.node_kind(declarator.id(ast).node_id()) == NodeKind::BindingIdentifier
                    && Value::is_undefined(ast, init)
                {
                    declarator.set_init(ast, None);
                }
            }
            kept.push(declarator);
        }
        let span = node.span(ast);
        if kept.is_empty() {
            return Some(if effects.is_empty() {
                ast.stmt_empty_statement(span)
            } else {
                let expression = statements::sequence(ast, &effects);
                ast.stmt_expression_statement(span, expression)
            });
        }
        debug_assert!(effects.is_empty());
        let declarators = ast.add_sub_range(kept);
        declaration.set_declarators(ast, declarators);
        // A `var` declaration is split here, into a block that the statement
        // list merges, and others with the statement list; see
        // `split_trailing`.
        if declaration.kind(ast) != VariableKind::Var {
            return None;
        }
        match self.split_declaration(ast, node, declaration)?.as_slice() {
            [] => Some(ast.stmt_empty_statement(span)),
            [statement] => (*statement != node).then_some(*statement),
            statements => {
                let body = ast.add_sub_range(statements.iter().copied());
                Some(ast.stmt_block_statement(span, body))
            }
        }
    }

    /// Replaces a removed class declaration with the side effects of its
    /// heritage. The analysis removed it only when its members have no side
    /// effects; see `effects::class_members`.
    pub(super) fn extract_class(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        class: Class,
    ) -> Option<Stmt> {
        let binding = class.id(ast)?;
        if !self.candidates.removed_classes.contains(binding.node_id()) {
            return None;
        }
        let span = node.span(ast);
        let heritage = class.super_class(ast).and_then(|heritage| {
            if self.options.side_effects {
                self.drop_value(ast, heritage)
            } else {
                Some(heritage)
            }
        });
        Some(match heritage {
            Some(heritage) => ast.stmt_expression_statement(span, heritage),
            None => ast.stmt_empty_statement(span),
        })
    }

    /// Handles a `VariableDeclaration` statement on entry. Returns `Some` when
    /// the entire declaration is removable and its children should be skipped.
    pub(super) fn enter_var_declaration_stmt(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        declaration: VariableDeclaration,
    ) -> Option<Stmt> {
        let kind = declaration.kind(ast);
        let original = declaration.declarators(ast);
        let is_var = kind == VariableKind::Var;
        if original.len() == 1
            && matches!(
                kind,
                VariableKind::Var | VariableKind::Let | VariableKind::Const
            )
        {
            let declarator = ast.get_node_in_sub_range(original.first().unwrap());
            let binding_id = match ast.kind_data(declarator.id(ast).node_id()) {
                NodeKindData::BindingIdentifier(binding) => Some(binding.node_id()),
                _ => None,
            };
            let (is_removable, is_extractable) = if let Some(binding) = binding_id {
                if self.candidates.constant_bindings.contains(binding) {
                    (true, false)
                } else if self.candidates.unused.contains(binding) {
                    if self.unused_declarator_is_removable(ast, declarator) {
                        (true, false)
                    } else {
                        let extractable = declarator.init(ast).is_some_and(|init| {
                            !crate::mangle::takes_name(
                                ast,
                                init,
                                self.options.keep_fn_names,
                                self.options.keep_class_names,
                            )
                        });
                        (false, extractable)
                    }
                } else {
                    (false, false)
                }
            } else {
                (false, false)
            };
            if is_var
                && !is_removable
                && !is_extractable
                && !declaration.declare(ast)
                && let Some(Some(scope)) = self.var_scopes.last_mut()
                && scope.target.is_none()
                && !scope.found
                && scope.lexical.is_none()
            {
                scope.target = Some(declaration);
                scope.found = true;
            }
            if is_var
                && self.options.typeofs
                && !self.candidates.typeofs.is_empty()
                && let Some(binding) = binding_id
                && self.candidates.typeofs.tracks_binding(binding)
                && primitive_initializer(ast, declarator)
            {
                self.primitive_bindings.insert(binding);
            }
            if is_removable {
                // Keep a barrier against turning a following string into a directive.
                let span = node.span(ast);
                return Some(Stmt::EmptyStatement(ast.empty_statement(span)));
            }
            if is_extractable {
                self.insert_extracted(declarator.node_id());
            }
            return None;
        }
        self.enter_var_declaration_stmt_multi(ast, node, declaration, kind, original)
    }

    #[inline(never)]
    fn enter_var_declaration_stmt_multi(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        declaration: VariableDeclaration,
        kind: VariableKind,
        original: SubRange<VariableDeclarator>,
    ) -> Option<Stmt> {
        let is_var = kind == VariableKind::Var;
        if is_var
            && !declaration.declare(ast)
            && let Some(Some(scope)) = self.var_scopes.last()
            && scope.target.is_none()
            && !scope.found
            && scope.lexical.is_none()
            && !original.iter().all(|id| {
                let declarator = ast.get_node_in_sub_range(id);
                self.removable(ast, declarator) || self.extractable(ast, declarator)
            })
            && let Some(Some(scope)) = self.var_scopes.last_mut()
        {
            scope.target = Some(declaration);
            scope.found = true;
        }
        if !matches!(
            kind,
            VariableKind::Var | VariableKind::Let | VariableKind::Const
        ) {
            return None;
        }
        // Initializers are inspected before their children are rewritten.
        // Loop headers are not statements: their implicit writes must not be
        // treated as an undefined initializer.
        if is_var && self.options.typeofs && !self.candidates.typeofs.is_empty() {
            for id in original.iter() {
                let declarator = ast.get_node_in_sub_range(id);
                if let NodeKindData::BindingIdentifier(binding) =
                    ast.kind_data(declarator.id(ast).node_id())
                    && self.candidates.typeofs.tracks_binding(binding.node_id())
                    && primitive_initializer(ast, declarator)
                {
                    self.primitive_bindings.insert(binding.node_id());
                }
            }
        }
        self.mark_extracted(ast, kind, original);
        if !original
            .iter()
            .any(|id| self.removable(ast, ast.get_node_in_sub_range(id)))
        {
            return None;
        }
        let kept: Vec<_> = original
            .iter()
            .map(|id| ast.get_node_in_sub_range(id))
            .filter(|declarator| !self.removable(ast, *declarator))
            .collect();
        if kept.is_empty() {
            // Keep a barrier against turning a following string into a directive.
            let span = node.span(ast);
            return Some(Stmt::EmptyStatement(ast.empty_statement(span)));
        }
        if kept.len() != original.len() {
            let declarators = ast.add_sub_range(kept);
            declaration.set_declarators(ast, declarators);
        }
        None
    }

    #[inline]
    pub(super) fn finish_extracted_stmt(&self, ast: &mut Ast<'_>, replacement: Stmt) -> Stmt {
        if (self.options.side_effects || self.options.negate_iife)
            && matches!(
                ast.kind_data(replacement.node_id()),
                NodeKindData::ExpressionStatement(_)
            )
            && let Some(dropped) = self.drop_statement_values(ast, replacement)
        {
            return dropped;
        }
        replacement
    }
}
