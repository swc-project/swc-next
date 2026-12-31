use swc_next_ecma_ast::{
    Argument, AssignmentOperator, AssignmentTarget, BindingIdentifier, BindingPattern, Decl,
    ExportNamedDeclaration, Expr, GetSpan, ImportDeclaration, ImportDeclarationSpecifierData,
    ImportOrExportKind, PropertyKey, SimpleAssignmentTarget, Stmt, SubRange, TsExportAssignment,
    TsImportEqualsDeclaration, TsModuleReferenceData, TsQualifiedName, TsQualifiedNameLeft,
    TsQualifiedNameLeftData, TsTypeName, TsTypeNameData, VariableKind,
};

use super::TypeScriptLowerer;

impl<'ast> TypeScriptLowerer<'_, 'ast> {
    /// Design metadata and global substitutions can add runtime reads. Wait
    /// until they are registered before pruning the input import bindings.
    pub(super) fn finish_imports(&mut self, program: swc_next_ecma_ast::Program) {
        let body = program.body(self.ast_ref());
        let mut keep = Vec::with_capacity(body.len());
        for slot in body.iter() {
            let stmt = self.ast_ref().get_node_in_sub_range(slot);
            if let Some(import) = stmt.as_import_declaration(self.ast_ref())
                && import.node_id().index() < self.state.semantic_node_count
                && !self.lower_import_declaration(import)
            {
                continue;
            }
            keep.push(stmt);
        }
        if keep.len() != body.len() {
            self.state.restore_esm = true;
            let body = self.ast().add_sub_range(keep);
            program.set_body(self.ast(), body);
        }
    }

    pub(super) fn lower_import_declaration(&mut self, declaration: ImportDeclaration) -> bool {
        if declaration.import_kind(self.ast_ref()) == ImportOrExportKind::Type {
            return false;
        }

        let specifiers = declaration.specifiers(self.ast_ref());
        let mut lowered: Option<Vec<_>> = None;
        for (index, specifier_id) in specifiers.iter().enumerate() {
            let specifier = self.ast_ref().get_node_in_sub_range(specifier_id);
            let data = self.ast_ref().import_declaration_specifier_data(specifier);
            let (local, explicit_type) = match data {
                ImportDeclarationSpecifierData::ImportSpecifier(specifier) => (
                    specifier.local(self.ast_ref()),
                    specifier.import_kind(self.ast_ref()) == ImportOrExportKind::Type,
                ),
                ImportDeclarationSpecifierData::ImportDefaultSpecifier(specifier) => {
                    (specifier.local(self.ast_ref()), false)
                }
                ImportDeclarationSpecifierData::ImportNamespaceSpecifier(specifier) => {
                    (specifier.local(self.ast_ref()), false)
                }
            };
            let keep = !explicit_type
                && (self.state.verbatim_module_syntax || self.binding_has_runtime_usage(local));
            if keep {
                if let ImportDeclarationSpecifierData::ImportSpecifier(specifier) = data {
                    specifier.set_import_kind(self.ast(), ImportOrExportKind::Value);
                }
                if let Some(output) = &mut lowered {
                    output.push(specifier);
                }
            } else {
                lowered.get_or_insert_with(|| {
                    let mut prefix = Vec::with_capacity(specifiers.len() - 1);
                    prefix.extend(
                        specifiers
                            .iter()
                            .take(index)
                            .map(|id| self.ast_ref().get_node_in_sub_range(id)),
                    );
                    prefix
                });
            }
        }

        if let Some(lowered) = lowered {
            if lowered.is_empty() && !self.state.verbatim_module_syntax {
                return false;
            }
            let specifiers = self.ast().add_sub_range(lowered);
            declaration.set_specifiers(self.ast(), specifiers);
        }
        declaration.set_import_kind(self.ast(), ImportOrExportKind::Value);
        true
    }

    pub(super) fn lower_export_named_declaration(
        &mut self,
        declaration: ExportNamedDeclaration,
    ) -> bool {
        if declaration.export_kind(self.ast_ref()) == ImportOrExportKind::Type {
            return false;
        }

        let specifiers = declaration.specifiers(self.ast_ref());
        let mut lowered: Option<Vec<_>> = None;
        for (index, specifier_id) in specifiers.iter().enumerate() {
            let specifier = self.ast_ref().get_node_in_sub_range(specifier_id);
            let explicit_type = specifier.export_kind(self.ast_ref()) == ImportOrExportKind::Type;
            let inferred_erasure = !self.state.verbatim_module_syntax
                && declaration.source(self.ast_ref()).is_none()
                && self.export_local_is_erased(specifier.local(self.ast_ref()));
            if !explicit_type && !inferred_erasure {
                specifier.set_export_kind(self.ast(), ImportOrExportKind::Value);
                if let Some(output) = &mut lowered {
                    output.push(specifier);
                }
            } else {
                lowered.get_or_insert_with(|| {
                    let mut prefix = Vec::with_capacity(specifiers.len() - 1);
                    prefix.extend(
                        specifiers
                            .iter()
                            .take(index)
                            .map(|id| self.ast_ref().get_node_in_sub_range(id)),
                    );
                    prefix
                });
            }
        }

        if let Some(lowered) = lowered {
            if lowered.is_empty() && !self.state.verbatim_module_syntax {
                return false;
            }
            let specifiers = self.ast().add_sub_range(lowered);
            declaration.set_specifiers(self.ast(), specifiers);
        }
        declaration.set_export_kind(self.ast(), ImportOrExportKind::Value);
        true
    }

    fn export_local_is_erased(&self, local: swc_next_ecma_ast::ModuleExportName) -> bool {
        let Some(identifier) = local.as_identifier_name(self.ast_ref()) else {
            return false;
        };
        self.export_reference_is_erased(identifier.node_id())
    }

    pub(super) fn export_expression_is_erased(&self, mut expression: Expr) -> bool {
        if self.state.verbatim_module_syntax {
            return false;
        }
        while let swc_next_ecma_ast::ExprData::ParenthesizedExpression(parenthesized) =
            self.ast_ref().expr_data(expression)
        {
            expression = parenthesized.expression(self.ast_ref());
        }
        if expression.as_identifier_reference(self.ast_ref()).is_none() {
            return false;
        }
        self.export_reference_is_erased(expression.node_id())
    }

    fn export_reference_is_erased(&self, node: swc_next_ecma_ast::NodeId) -> bool {
        let Some(id) = self.ctx.semantic().reference_of(node) else {
            return false;
        };
        self.ctx.semantic().reference(id).symbol.is_some()
            && self
                .ctx
                .typescript()
                .reference_value_target(self.ctx.semantic(), id)
                .is_none_or(|symbol| self.state.analysis.value_is_erased(symbol))
    }

    fn binding_has_runtime_usage(&self, binding: BindingIdentifier) -> bool {
        self.ctx
            .semantic()
            .symbol_of(binding.node_id())
            .is_none_or(|symbol| {
                self.state
                    .analysis
                    .has_runtime_usage(symbol, self.ctx.semantic())
            })
    }

    pub(super) fn import_equals_is_erased(&self, declaration: TsImportEqualsDeclaration) -> bool {
        self.state
            .analysis
            .import_equals_is_erased(declaration.node_id())
    }

    pub(super) fn lower_import_equals(
        &mut self,
        declaration: TsImportEqualsDeclaration,
        exported: bool,
    ) -> Option<Stmt> {
        if self.import_equals_is_erased(declaration) {
            return None;
        }
        let binding = declaration.id(self.ast_ref());
        if !exported
            && !self.state.verbatim_module_syntax
            && !self.binding_has_runtime_usage(binding)
        {
            return None;
        }

        let module_reference = declaration.module_reference(self.ast_ref());
        let kind = match self.ast_ref().ts_module_reference_data(module_reference) {
            TsModuleReferenceData::TsTypeName(_) => VariableKind::Var,
            TsModuleReferenceData::TsExternalModuleReference(_) => VariableKind::Const,
        };
        let initializer = self.lower_import_equals_initializer(declaration);
        let span = declaration.span(self.ast_ref());
        let declarator = self.ast().variable_declarator(
            span,
            BindingPattern::BindingIdentifier(binding),
            None,
            Some(initializer),
            false,
        );
        let declarators = self.ast().add_sub_range([declarator]);
        let declaration = self
            .ast()
            .variable_declaration(span, kind, declarators, false);
        let declaration = Decl::VariableDeclaration(declaration);
        if exported {
            Some(self.ast().stmt_export_named_declaration(
                span,
                Some(declaration),
                SubRange::empty(),
                None,
                SubRange::empty(),
                ImportOrExportKind::Value,
            ))
        } else {
            Some(Stmt::Declaration(declaration))
        }
    }

    /// With module preservation, TypeScript's require and export assignments
    /// use CommonJS at the statement site. Explicit formats consume the
    /// assignments later, along with the other module dependencies.
    pub(super) fn export_assignment(&mut self, export: TsExportAssignment) -> Stmt {
        let span = export.span(self.ctx.ast);
        let module = self.ctx.host_global("module");
        let target = self.ctx.member(module, "exports");
        let target = SimpleAssignmentTarget::MemberExpression(
            target.as_member_expression(self.ctx.ast).unwrap(),
        );
        let value = self.ctx.ast.expr_assignment_expression(
            span,
            AssignmentTarget::SimpleAssignmentTarget(target),
            export.expression(self.ctx.ast),
            AssignmentOperator::Assign,
        );
        self.ctx.ast.stmt_expression_statement(span, value)
    }

    pub(super) fn lower_import_equals_initializer(
        &mut self,
        declaration: TsImportEqualsDeclaration,
    ) -> Expr {
        let module_reference = declaration.module_reference(self.ast_ref());
        match self.ast_ref().ts_module_reference_data(module_reference) {
            TsModuleReferenceData::TsTypeName(type_name) => self.lower_type_name(type_name),
            TsModuleReferenceData::TsExternalModuleReference(reference) => {
                let span = reference.span(self.ast_ref());
                let source = Expr::StringLiteral(reference.expression(self.ast_ref()));
                if self.ctx.converts_modules() {
                    self.ast()
                        .expr_import_expression(span, source, None, None, true)
                } else {
                    self.state.commonjs_assignment = true;
                    let require = self.ctx.host_global("require");
                    self.ctx.call(require, [Argument::Expr(source)])
                }
            }
        }
    }

    fn lower_type_name(&mut self, type_name: TsTypeName) -> Expr {
        match self.ast_ref().ts_type_name_data(type_name) {
            TsTypeNameData::IdentifierReference(identifier) => {
                Expr::IdentifierReference(identifier)
            }
            TsTypeNameData::TsQualifiedName(qualified) => self.lower_qualified_name(qualified),
        }
    }

    fn lower_qualified_name(&mut self, qualified: TsQualifiedName) -> Expr {
        let left = qualified.left(self.ast_ref());
        let right = qualified.right(self.ast_ref());
        let span = qualified.span(self.ast_ref());
        let object = self.lower_qualified_name_left(left);
        self.ast().expr_member_expression(
            span,
            object,
            PropertyKey::IdentifierName(right),
            false,
            false,
        )
    }

    fn lower_qualified_name_left(&mut self, left: TsQualifiedNameLeft) -> Expr {
        match self.ast_ref().ts_qualified_name_left_data(left) {
            TsQualifiedNameLeftData::IdentifierReference(identifier) => {
                Expr::IdentifierReference(identifier)
            }
            TsQualifiedNameLeftData::IdentifierName(identifier) => {
                let span = identifier.span(self.ast_ref());
                let name = identifier.name(self.ast_ref());
                Expr::IdentifierReference(self.ast().identifier_reference(span, name))
            }
            TsQualifiedNameLeftData::BindingIdentifier(identifier) => {
                let span = identifier.span(self.ast_ref());
                let name = identifier.name(self.ast_ref());
                Expr::IdentifierReference(self.ast().identifier_reference(span, name))
            }
            TsQualifiedNameLeftData::ThisExpression(this) => Expr::ThisExpression(this),
            TsQualifiedNameLeftData::TsQualifiedName(qualified) => {
                self.lower_qualified_name(qualified)
            }
        }
    }
}
