#![allow(unused, clippy::too_many_arguments)]
use crate::safe::{Ast, Key};
use crate::*;
impl<'a, 'id> Ast<'a, 'id> {
    #[inline(always)]
    pub fn program(
        &mut self,
        span: Span,
        directives: Key<'id, SubRange<Directive>>,
        body: Key<'id, SubRange<Stmt>>,
        hashbang: Option<Key<'id, Hashbang>>,
    ) -> Key<'id, Program> {
        Key::new(self.inner.program(
            span,
            (directives).raw,
            (body).raw,
            (hashbang).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn stmt_block_statement(
        &mut self,
        span: Span,
        body: Key<'id, SubRange<Stmt>>,
    ) -> Key<'id, Stmt> {
        Key::new(self.inner.stmt_block_statement(span, (body).raw))
    }
    #[inline(always)]
    pub fn stmt_break_statement(
        &mut self,
        span: Span,
        label: Option<Key<'id, LabelIdentifier>>,
    ) -> Key<'id, Stmt> {
        Key::new(
            self.inner
                .stmt_break_statement(span, (label).map(Key::into_raw)),
        )
    }
    #[inline(always)]
    pub fn stmt_continue_statement(
        &mut self,
        span: Span,
        label: Option<Key<'id, LabelIdentifier>>,
    ) -> Key<'id, Stmt> {
        Key::new(
            self.inner
                .stmt_continue_statement(span, (label).map(Key::into_raw)),
        )
    }
    #[inline(always)]
    pub fn stmt_debugger_statement(&mut self, span: Span) -> Key<'id, Stmt> {
        Key::new(self.inner.stmt_debugger_statement(span))
    }
    #[inline(always)]
    pub fn stmt_do_while_statement(
        &mut self,
        span: Span,
        body: Key<'id, Stmt>,
        test: Key<'id, Expr>,
    ) -> Key<'id, Stmt> {
        Key::new(
            self.inner
                .stmt_do_while_statement(span, (body).raw, (test).raw),
        )
    }
    #[inline(always)]
    pub fn stmt_empty_statement(&mut self, span: Span) -> Key<'id, Stmt> {
        Key::new(self.inner.stmt_empty_statement(span))
    }
    #[inline(always)]
    pub fn stmt_expression_statement(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, Stmt> {
        Key::new(self.inner.stmt_expression_statement(span, (expression).raw))
    }
    #[inline(always)]
    pub fn stmt_for_in_statement(
        &mut self,
        span: Span,
        left: Key<'id, ForStatementLeft>,
        right: Key<'id, Expr>,
        body: Key<'id, Stmt>,
    ) -> Key<'id, Stmt> {
        Key::new(
            self.inner
                .stmt_for_in_statement(span, (left).raw, (right).raw, (body).raw),
        )
    }
    #[inline(always)]
    pub fn stmt_for_of_statement(
        &mut self,
        span: Span,
        left: Key<'id, ForStatementLeft>,
        right: Key<'id, Expr>,
        body: Key<'id, Stmt>,
        r#await: bool,
    ) -> Key<'id, Stmt> {
        Key::new(self.inner.stmt_for_of_statement(
            span,
            (left).raw,
            (right).raw,
            (body).raw,
            r#await,
        ))
    }
    #[inline(always)]
    pub fn stmt_for_statement(
        &mut self,
        span: Span,
        init: Option<Key<'id, ForStatementInit>>,
        test: Option<Key<'id, Expr>>,
        update: Option<Key<'id, Expr>>,
        body: Key<'id, Stmt>,
    ) -> Key<'id, Stmt> {
        Key::new(self.inner.stmt_for_statement(
            span,
            (init).map(Key::into_raw),
            (test).map(Key::into_raw),
            (update).map(Key::into_raw),
            (body).raw,
        ))
    }
    #[inline(always)]
    pub fn stmt_if_statement(
        &mut self,
        span: Span,
        test: Key<'id, Expr>,
        consequent: Key<'id, Stmt>,
        alternate: Option<Key<'id, Stmt>>,
    ) -> Key<'id, Stmt> {
        Key::new(self.inner.stmt_if_statement(
            span,
            (test).raw,
            (consequent).raw,
            (alternate).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn stmt_labeled_statement(
        &mut self,
        span: Span,
        label: Key<'id, LabelIdentifier>,
        body: Key<'id, Stmt>,
    ) -> Key<'id, Stmt> {
        Key::new(
            self.inner
                .stmt_labeled_statement(span, (label).raw, (body).raw),
        )
    }
    #[inline(always)]
    pub fn stmt_return_statement(
        &mut self,
        span: Span,
        argument: Option<Key<'id, Expr>>,
    ) -> Key<'id, Stmt> {
        Key::new(
            self.inner
                .stmt_return_statement(span, (argument).map(Key::into_raw)),
        )
    }
    #[inline(always)]
    pub fn stmt_switch_statement(
        &mut self,
        span: Span,
        discriminant: Key<'id, Expr>,
        cases: Key<'id, SubRange<SwitchCase>>,
    ) -> Key<'id, Stmt> {
        Key::new(
            self.inner
                .stmt_switch_statement(span, (discriminant).raw, (cases).raw),
        )
    }
    #[inline(always)]
    pub fn stmt_throw_statement(&mut self, span: Span, argument: Key<'id, Expr>) -> Key<'id, Stmt> {
        Key::new(self.inner.stmt_throw_statement(span, (argument).raw))
    }
    #[inline(always)]
    pub fn stmt_try_statement(
        &mut self,
        span: Span,
        block: Key<'id, BlockStatement>,
        handler: Option<Key<'id, CatchClause>>,
        finalizer: Option<Key<'id, BlockStatement>>,
    ) -> Key<'id, Stmt> {
        Key::new(self.inner.stmt_try_statement(
            span,
            (block).raw,
            (handler).map(Key::into_raw),
            (finalizer).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn stmt_while_statement(
        &mut self,
        span: Span,
        test: Key<'id, Expr>,
        body: Key<'id, Stmt>,
    ) -> Key<'id, Stmt> {
        Key::new(
            self.inner
                .stmt_while_statement(span, (test).raw, (body).raw),
        )
    }
    #[inline(always)]
    pub fn stmt_with_statement(
        &mut self,
        span: Span,
        object: Key<'id, Expr>,
        body: Key<'id, Stmt>,
    ) -> Key<'id, Stmt> {
        Key::new(
            self.inner
                .stmt_with_statement(span, (object).raw, (body).raw),
        )
    }
    #[inline(always)]
    pub fn stmt_decl_variable_declaration(
        &mut self,
        span: Span,
        kind: VariableKind,
        declarators: Key<'id, SubRange<VariableDeclarator>>,
        declare: bool,
    ) -> Key<'id, Stmt> {
        Key::new(
            self.inner
                .stmt_decl_variable_declaration(span, kind, (declarators).raw, declare),
        )
    }
    #[inline(always)]
    pub fn stmt_decl_function(
        &mut self,
        span: Span,
        function_type: FunctionType,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        this_param: Option<Key<'id, TsThisParameter>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        body: Key<'id, FunctionBody>,
        generator: bool,
        r#async: bool,
    ) -> Key<'id, Stmt> {
        Key::new(self.inner.stmt_decl_function(
            span,
            function_type,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (this_param).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
            (body).raw,
            generator,
            r#async,
        ))
    }
    #[inline(always)]
    pub fn stmt_decl_class(
        &mut self,
        span: Span,
        class_type: ClassType,
        decorators: Key<'id, SubRange<Decorator>>,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        super_class: Option<Key<'id, Expr>>,
        super_type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        implements: Key<'id, SubRange<TsClassImplements>>,
        body: Key<'id, ClassBody>,
        r#abstract: bool,
        declare: bool,
    ) -> Key<'id, Stmt> {
        Key::new(self.inner.stmt_decl_class(
            span,
            class_type,
            (decorators).raw,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (super_class).map(Key::into_raw),
            (super_type_arguments).map(Key::into_raw),
            (implements).raw,
            (body).raw,
            r#abstract,
            declare,
        ))
    }
    #[inline(always)]
    pub fn stmt_decl_ts_function(
        &mut self,
        span: Span,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        this_param: Option<Key<'id, TsThisParameter>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        generator: bool,
        r#async: bool,
        declare: bool,
    ) -> Key<'id, Stmt> {
        Key::new(self.inner.stmt_decl_ts_function(
            span,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (this_param).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
            generator,
            r#async,
            declare,
        ))
    }
    #[inline(always)]
    pub fn stmt_decl_ts_type_alias_declaration(
        &mut self,
        span: Span,
        id: Key<'id, BindingIdentifier>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        type_annotation: Key<'id, TsType>,
        declare: bool,
    ) -> Key<'id, Stmt> {
        Key::new(self.inner.stmt_decl_ts_type_alias_declaration(
            span,
            (id).raw,
            (type_parameters).map(Key::into_raw),
            (type_annotation).raw,
            declare,
        ))
    }
    #[inline(always)]
    pub fn stmt_decl_ts_interface_declaration(
        &mut self,
        span: Span,
        id: Key<'id, BindingIdentifier>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        extends: Key<'id, SubRange<TsInterfaceHeritage>>,
        body: Key<'id, TsInterfaceBody>,
        declare: bool,
    ) -> Key<'id, Stmt> {
        Key::new(self.inner.stmt_decl_ts_interface_declaration(
            span,
            (id).raw,
            (type_parameters).map(Key::into_raw),
            (extends).raw,
            (body).raw,
            declare,
        ))
    }
    #[inline(always)]
    pub fn stmt_decl_ts_enum_declaration(
        &mut self,
        span: Span,
        id: Key<'id, BindingIdentifier>,
        body: Key<'id, TsEnumBody>,
        is_const: bool,
        declare: bool,
    ) -> Key<'id, Stmt> {
        Key::new(self.inner.stmt_decl_ts_enum_declaration(
            span,
            (id).raw,
            (body).raw,
            is_const,
            declare,
        ))
    }
    #[inline(always)]
    pub fn stmt_decl_ts_module_declaration(
        &mut self,
        span: Span,
        id: Key<'id, TsModuleName>,
        attributes: Option<Key<'id, TsTypeLiteral>>,
        body: Option<Key<'id, TsModuleBody>>,
        kind: TsModuleDeclarationKind,
        declare: bool,
    ) -> Key<'id, Stmt> {
        Key::new(self.inner.stmt_decl_ts_module_declaration(
            span,
            (id).raw,
            (attributes).map(Key::into_raw),
            (body).map(Key::into_raw),
            kind,
            declare,
        ))
    }
    #[inline(always)]
    pub fn stmt_decl_ts_global_declaration(
        &mut self,
        span: Span,
        id: Key<'id, IdentifierName>,
        body: Key<'id, TsModuleBlock>,
        declare: bool,
    ) -> Key<'id, Stmt> {
        Key::new(
            self.inner
                .stmt_decl_ts_global_declaration(span, (id).raw, (body).raw, declare),
        )
    }
    #[inline(always)]
    pub fn stmt_decl_ts_import_equals_declaration(
        &mut self,
        span: Span,
        id: Key<'id, BindingIdentifier>,
        module_reference: Key<'id, TsModuleReference>,
        import_kind: ImportOrExportKind,
    ) -> Key<'id, Stmt> {
        Key::new(self.inner.stmt_decl_ts_import_equals_declaration(
            span,
            (id).raw,
            (module_reference).raw,
            import_kind,
        ))
    }
    #[inline(always)]
    pub fn stmt_import_declaration(
        &mut self,
        span: Span,
        specifiers: Key<'id, SubRange<ImportDeclarationSpecifier>>,
        source: Key<'id, StringLiteral>,
        attributes: Key<'id, SubRange<ImportAttribute>>,
        phase: Option<ImportPhase>,
        import_kind: ImportOrExportKind,
    ) -> Key<'id, Stmt> {
        Key::new(self.inner.stmt_import_declaration(
            span,
            (specifiers).raw,
            (source).raw,
            (attributes).raw,
            phase,
            import_kind,
        ))
    }
    #[inline(always)]
    pub fn stmt_export_named_declaration(
        &mut self,
        span: Span,
        declaration: Option<Key<'id, Decl>>,
        specifiers: Key<'id, SubRange<ExportSpecifier>>,
        source: Option<Key<'id, StringLiteral>>,
        attributes: Key<'id, SubRange<ImportAttribute>>,
        export_kind: ImportOrExportKind,
    ) -> Key<'id, Stmt> {
        Key::new(self.inner.stmt_export_named_declaration(
            span,
            (declaration).map(Key::into_raw),
            (specifiers).raw,
            (source).map(Key::into_raw),
            (attributes).raw,
            export_kind,
        ))
    }
    #[inline(always)]
    pub fn stmt_export_default_declaration(
        &mut self,
        span: Span,
        declaration: Key<'id, ExportDefaultDeclarationKind>,
    ) -> Key<'id, Stmt> {
        Key::new(
            self.inner
                .stmt_export_default_declaration(span, (declaration).raw),
        )
    }
    #[inline(always)]
    pub fn stmt_export_all_declaration(
        &mut self,
        span: Span,
        exported: Option<Key<'id, ModuleExportName>>,
        source: Key<'id, StringLiteral>,
        attributes: Key<'id, SubRange<ImportAttribute>>,
        export_kind: ImportOrExportKind,
    ) -> Key<'id, Stmt> {
        Key::new(self.inner.stmt_export_all_declaration(
            span,
            (exported).map(Key::into_raw),
            (source).raw,
            (attributes).raw,
            export_kind,
        ))
    }
    #[inline(always)]
    pub fn stmt_ts_export_assignment(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, Stmt> {
        Key::new(self.inner.stmt_ts_export_assignment(span, (expression).raw))
    }
    #[inline(always)]
    pub fn stmt_ts_namespace_export_declaration(
        &mut self,
        span: Span,
        id: Key<'id, IdentifierName>,
    ) -> Key<'id, Stmt> {
        Key::new(
            self.inner
                .stmt_ts_namespace_export_declaration(span, (id).raw),
        )
    }
    #[inline(always)]
    pub fn decl_variable_declaration(
        &mut self,
        span: Span,
        kind: VariableKind,
        declarators: Key<'id, SubRange<VariableDeclarator>>,
        declare: bool,
    ) -> Key<'id, Decl> {
        Key::new(
            self.inner
                .decl_variable_declaration(span, kind, (declarators).raw, declare),
        )
    }
    #[inline(always)]
    pub fn decl_function(
        &mut self,
        span: Span,
        function_type: FunctionType,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        this_param: Option<Key<'id, TsThisParameter>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        body: Key<'id, FunctionBody>,
        generator: bool,
        r#async: bool,
    ) -> Key<'id, Decl> {
        Key::new(self.inner.decl_function(
            span,
            function_type,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (this_param).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
            (body).raw,
            generator,
            r#async,
        ))
    }
    #[inline(always)]
    pub fn decl_class(
        &mut self,
        span: Span,
        class_type: ClassType,
        decorators: Key<'id, SubRange<Decorator>>,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        super_class: Option<Key<'id, Expr>>,
        super_type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        implements: Key<'id, SubRange<TsClassImplements>>,
        body: Key<'id, ClassBody>,
        r#abstract: bool,
        declare: bool,
    ) -> Key<'id, Decl> {
        Key::new(self.inner.decl_class(
            span,
            class_type,
            (decorators).raw,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (super_class).map(Key::into_raw),
            (super_type_arguments).map(Key::into_raw),
            (implements).raw,
            (body).raw,
            r#abstract,
            declare,
        ))
    }
    #[inline(always)]
    pub fn decl_ts_function(
        &mut self,
        span: Span,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        this_param: Option<Key<'id, TsThisParameter>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        generator: bool,
        r#async: bool,
        declare: bool,
    ) -> Key<'id, Decl> {
        Key::new(self.inner.decl_ts_function(
            span,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (this_param).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
            generator,
            r#async,
            declare,
        ))
    }
    #[inline(always)]
    pub fn decl_ts_type_alias_declaration(
        &mut self,
        span: Span,
        id: Key<'id, BindingIdentifier>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        type_annotation: Key<'id, TsType>,
        declare: bool,
    ) -> Key<'id, Decl> {
        Key::new(self.inner.decl_ts_type_alias_declaration(
            span,
            (id).raw,
            (type_parameters).map(Key::into_raw),
            (type_annotation).raw,
            declare,
        ))
    }
    #[inline(always)]
    pub fn decl_ts_interface_declaration(
        &mut self,
        span: Span,
        id: Key<'id, BindingIdentifier>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        extends: Key<'id, SubRange<TsInterfaceHeritage>>,
        body: Key<'id, TsInterfaceBody>,
        declare: bool,
    ) -> Key<'id, Decl> {
        Key::new(self.inner.decl_ts_interface_declaration(
            span,
            (id).raw,
            (type_parameters).map(Key::into_raw),
            (extends).raw,
            (body).raw,
            declare,
        ))
    }
    #[inline(always)]
    pub fn decl_ts_enum_declaration(
        &mut self,
        span: Span,
        id: Key<'id, BindingIdentifier>,
        body: Key<'id, TsEnumBody>,
        is_const: bool,
        declare: bool,
    ) -> Key<'id, Decl> {
        Key::new(
            self.inner
                .decl_ts_enum_declaration(span, (id).raw, (body).raw, is_const, declare),
        )
    }
    #[inline(always)]
    pub fn decl_ts_module_declaration(
        &mut self,
        span: Span,
        id: Key<'id, TsModuleName>,
        attributes: Option<Key<'id, TsTypeLiteral>>,
        body: Option<Key<'id, TsModuleBody>>,
        kind: TsModuleDeclarationKind,
        declare: bool,
    ) -> Key<'id, Decl> {
        Key::new(self.inner.decl_ts_module_declaration(
            span,
            (id).raw,
            (attributes).map(Key::into_raw),
            (body).map(Key::into_raw),
            kind,
            declare,
        ))
    }
    #[inline(always)]
    pub fn decl_ts_global_declaration(
        &mut self,
        span: Span,
        id: Key<'id, IdentifierName>,
        body: Key<'id, TsModuleBlock>,
        declare: bool,
    ) -> Key<'id, Decl> {
        Key::new(
            self.inner
                .decl_ts_global_declaration(span, (id).raw, (body).raw, declare),
        )
    }
    #[inline(always)]
    pub fn decl_ts_import_equals_declaration(
        &mut self,
        span: Span,
        id: Key<'id, BindingIdentifier>,
        module_reference: Key<'id, TsModuleReference>,
        import_kind: ImportOrExportKind,
    ) -> Key<'id, Decl> {
        Key::new(self.inner.decl_ts_import_equals_declaration(
            span,
            (id).raw,
            (module_reference).raw,
            import_kind,
        ))
    }
    #[inline(always)]
    pub fn expr_identifier_reference(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, Expr> {
        Key::new(self.inner.expr_identifier_reference(span, (name).raw))
    }
    #[inline(always)]
    pub fn expr_this_expression(&mut self, span: Span) -> Key<'id, Expr> {
        Key::new(self.inner.expr_this_expression(span))
    }
    #[inline(always)]
    pub fn expr_super(&mut self, span: Span) -> Key<'id, Expr> {
        Key::new(self.inner.expr_super(span))
    }
    #[inline(always)]
    pub fn expr_meta_property(
        &mut self,
        span: Span,
        meta: Key<'id, IdentifierName>,
        property: Key<'id, IdentifierName>,
    ) -> Key<'id, Expr> {
        Key::new(
            self.inner
                .expr_meta_property(span, (meta).raw, (property).raw),
        )
    }
    #[inline(always)]
    pub fn expr_string_literal(
        &mut self,
        span: Span,
        value: Key<'id, AstWtf8>,
        raw: Key<'id, AstUtf8>,
    ) -> Key<'id, Expr> {
        Key::new(self.inner.expr_string_literal(span, (value).raw, (raw).raw))
    }
    #[inline(always)]
    pub fn expr_numeric_literal(
        &mut self,
        span: Span,
        value: f64,
        raw: Option<Key<'id, AstUtf8>>,
    ) -> Key<'id, Expr> {
        Key::new(
            self.inner
                .expr_numeric_literal(span, value, (raw).map(Key::into_raw)),
        )
    }
    #[inline(always)]
    pub fn expr_big_int_literal(&mut self, span: Span, raw: Key<'id, AstUtf8>) -> Key<'id, Expr> {
        Key::new(self.inner.expr_big_int_literal(span, (raw).raw))
    }
    #[inline(always)]
    pub fn expr_boolean_literal(&mut self, span: Span, value: bool) -> Key<'id, Expr> {
        Key::new(self.inner.expr_boolean_literal(span, value))
    }
    #[inline(always)]
    pub fn expr_null_literal(&mut self, span: Span) -> Key<'id, Expr> {
        Key::new(self.inner.expr_null_literal(span))
    }
    #[inline(always)]
    pub fn expr_reg_exp_literal(
        &mut self,
        span: Span,
        pattern: Key<'id, AstUtf8>,
        flags: Key<'id, AstUtf8>,
    ) -> Key<'id, Expr> {
        Key::new(
            self.inner
                .expr_reg_exp_literal(span, (pattern).raw, (flags).raw),
        )
    }
    #[inline(always)]
    pub fn expr_template_literal(
        &mut self,
        span: Span,
        quasis: Key<'id, SubRange<TemplateElement>>,
        expressions: Key<'id, SubRange<Expr>>,
    ) -> Key<'id, Expr> {
        Key::new(
            self.inner
                .expr_template_literal(span, (quasis).raw, (expressions).raw),
        )
    }
    #[inline(always)]
    pub fn expr_binary_expression(
        &mut self,
        span: Span,
        left: Key<'id, Expr>,
        right: Key<'id, Expr>,
        operator: BinaryOperator,
    ) -> Key<'id, Expr> {
        Key::new(
            self.inner
                .expr_binary_expression(span, (left).raw, (right).raw, operator),
        )
    }
    #[inline(always)]
    pub fn expr_logical_expression(
        &mut self,
        span: Span,
        left: Key<'id, Expr>,
        right: Key<'id, Expr>,
        operator: LogicalOperator,
    ) -> Key<'id, Expr> {
        Key::new(
            self.inner
                .expr_logical_expression(span, (left).raw, (right).raw, operator),
        )
    }
    #[inline(always)]
    pub fn expr_unary_expression(
        &mut self,
        span: Span,
        argument: Key<'id, Expr>,
        operator: UnaryOperator,
    ) -> Key<'id, Expr> {
        Key::new(
            self.inner
                .expr_unary_expression(span, (argument).raw, operator),
        )
    }
    #[inline(always)]
    pub fn expr_update_expression(
        &mut self,
        span: Span,
        argument: Key<'id, SimpleAssignmentTarget>,
        operator: UpdateOperator,
        prefix: bool,
    ) -> Key<'id, Expr> {
        Key::new(
            self.inner
                .expr_update_expression(span, (argument).raw, operator, prefix),
        )
    }
    #[inline(always)]
    pub fn expr_assignment_expression(
        &mut self,
        span: Span,
        left: Key<'id, AssignmentTarget>,
        right: Key<'id, Expr>,
        operator: AssignmentOperator,
    ) -> Key<'id, Expr> {
        Key::new(
            self.inner
                .expr_assignment_expression(span, (left).raw, (right).raw, operator),
        )
    }
    #[inline(always)]
    pub fn expr_conditional_expression(
        &mut self,
        span: Span,
        test: Key<'id, Expr>,
        consequent: Key<'id, Expr>,
        alternate: Key<'id, Expr>,
    ) -> Key<'id, Expr> {
        Key::new(self.inner.expr_conditional_expression(
            span,
            (test).raw,
            (consequent).raw,
            (alternate).raw,
        ))
    }
    #[inline(always)]
    pub fn expr_sequence_expression(
        &mut self,
        span: Span,
        expressions: Key<'id, SubRange<Expr>>,
    ) -> Key<'id, Expr> {
        Key::new(self.inner.expr_sequence_expression(span, (expressions).raw))
    }
    #[inline(always)]
    pub fn expr_member_expression(
        &mut self,
        span: Span,
        object: Key<'id, Expr>,
        property: Key<'id, PropertyKey>,
        computed: bool,
        optional: bool,
    ) -> Key<'id, Expr> {
        Key::new(self.inner.expr_member_expression(
            span,
            (object).raw,
            (property).raw,
            computed,
            optional,
        ))
    }
    #[inline(always)]
    pub fn expr_call_expression(
        &mut self,
        span: Span,
        callee: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        arguments: Key<'id, SubRange<Argument>>,
        optional: bool,
        pure: bool,
    ) -> Key<'id, Expr> {
        Key::new(self.inner.expr_call_expression(
            span,
            (callee).raw,
            (type_arguments).map(Key::into_raw),
            (arguments).raw,
            optional,
            pure,
        ))
    }
    #[inline(always)]
    pub fn expr_chain_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, Expr> {
        Key::new(self.inner.expr_chain_expression(span, (expression).raw))
    }
    #[inline(always)]
    pub fn expr_new_expression(
        &mut self,
        span: Span,
        callee: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        arguments: Key<'id, SubRange<Argument>>,
    ) -> Key<'id, Expr> {
        Key::new(self.inner.expr_new_expression(
            span,
            (callee).raw,
            (type_arguments).map(Key::into_raw),
            (arguments).raw,
        ))
    }
    #[inline(always)]
    pub fn expr_tagged_template_expression(
        &mut self,
        span: Span,
        tag: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        quasi: Key<'id, TemplateLiteral>,
    ) -> Key<'id, Expr> {
        Key::new(self.inner.expr_tagged_template_expression(
            span,
            (tag).raw,
            (type_arguments).map(Key::into_raw),
            (quasi).raw,
        ))
    }
    #[inline(always)]
    pub fn expr_arrow_function_expression(
        &mut self,
        span: Span,
        expression: bool,
        r#async: bool,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        body: Key<'id, ArrowFunctionBody>,
    ) -> Key<'id, Expr> {
        Key::new(self.inner.expr_arrow_function_expression(
            span,
            expression,
            r#async,
            (type_parameters).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
            (body).raw,
        ))
    }
    #[inline(always)]
    pub fn expr_array_expression(
        &mut self,
        span: Span,
        elements: Key<'id, SubRange<Option<Argument>>>,
    ) -> Key<'id, Expr> {
        Key::new(self.inner.expr_array_expression(span, (elements).raw))
    }
    #[inline(always)]
    pub fn expr_object_expression(
        &mut self,
        span: Span,
        properties: Key<'id, SubRange<ObjectPropertyKind>>,
    ) -> Key<'id, Expr> {
        Key::new(self.inner.expr_object_expression(span, (properties).raw))
    }
    #[inline(always)]
    pub fn expr_parenthesized_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, Expr> {
        Key::new(
            self.inner
                .expr_parenthesized_expression(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn expr_function(
        &mut self,
        span: Span,
        function_type: FunctionType,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        this_param: Option<Key<'id, TsThisParameter>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        body: Key<'id, FunctionBody>,
        generator: bool,
        r#async: bool,
    ) -> Key<'id, Expr> {
        Key::new(self.inner.expr_function(
            span,
            function_type,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (this_param).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
            (body).raw,
            generator,
            r#async,
        ))
    }
    #[inline(always)]
    pub fn expr_class(
        &mut self,
        span: Span,
        class_type: ClassType,
        decorators: Key<'id, SubRange<Decorator>>,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        super_class: Option<Key<'id, Expr>>,
        super_type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        implements: Key<'id, SubRange<TsClassImplements>>,
        body: Key<'id, ClassBody>,
        r#abstract: bool,
        declare: bool,
    ) -> Key<'id, Expr> {
        Key::new(self.inner.expr_class(
            span,
            class_type,
            (decorators).raw,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (super_class).map(Key::into_raw),
            (super_type_arguments).map(Key::into_raw),
            (implements).raw,
            (body).raw,
            r#abstract,
            declare,
        ))
    }
    #[inline(always)]
    pub fn expr_import_expression(
        &mut self,
        span: Span,
        source: Key<'id, Expr>,
        options: Option<Key<'id, Expr>>,
        phase: Option<ImportPhase>,
        sync: bool,
    ) -> Key<'id, Expr> {
        Key::new(self.inner.expr_import_expression(
            span,
            (source).raw,
            (options).map(Key::into_raw),
            phase,
            sync,
        ))
    }
    #[inline(always)]
    pub fn expr_await_expression(
        &mut self,
        span: Span,
        argument: Key<'id, Expr>,
    ) -> Key<'id, Expr> {
        Key::new(self.inner.expr_await_expression(span, (argument).raw))
    }
    #[inline(always)]
    pub fn expr_yield_expression(
        &mut self,
        span: Span,
        argument: Option<Key<'id, Expr>>,
        delegate: bool,
    ) -> Key<'id, Expr> {
        Key::new(
            self.inner
                .expr_yield_expression(span, (argument).map(Key::into_raw), delegate),
        )
    }
    #[inline(always)]
    pub fn expr_private_identifier(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, Expr> {
        Key::new(self.inner.expr_private_identifier(span, (name).raw))
    }
    #[inline(always)]
    pub fn expr_ts_as_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, Expr> {
        Key::new(
            self.inner
                .expr_ts_as_expression(span, (expression).raw, (type_annotation).raw),
        )
    }
    #[inline(always)]
    pub fn expr_ts_satisfies_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, Expr> {
        Key::new(self.inner.expr_ts_satisfies_expression(
            span,
            (expression).raw,
            (type_annotation).raw,
        ))
    }
    #[inline(always)]
    pub fn expr_ts_type_assertion(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
        expression: Key<'id, Expr>,
    ) -> Key<'id, Expr> {
        Key::new(
            self.inner
                .expr_ts_type_assertion(span, (type_annotation).raw, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn expr_ts_non_null_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, Expr> {
        Key::new(
            self.inner
                .expr_ts_non_null_expression(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn expr_ts_instantiation_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_arguments: Key<'id, TsTypeParameterInstantiation>,
    ) -> Key<'id, Expr> {
        Key::new(self.inner.expr_ts_instantiation_expression(
            span,
            (expression).raw,
            (type_arguments).raw,
        ))
    }
    #[inline(always)]
    pub fn expr_jsx_element(
        &mut self,
        span: Span,
        opening_element: Key<'id, JsxOpeningElement>,
        children: Key<'id, SubRange<JsxChild>>,
        closing_element: Option<Key<'id, JsxClosingElement>>,
    ) -> Key<'id, Expr> {
        Key::new(self.inner.expr_jsx_element(
            span,
            (opening_element).raw,
            (children).raw,
            (closing_element).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn expr_jsx_fragment(
        &mut self,
        span: Span,
        opening_fragment: Key<'id, JsxOpeningFragment>,
        children: Key<'id, SubRange<JsxChild>>,
        closing_fragment: Key<'id, JsxClosingFragment>,
    ) -> Key<'id, Expr> {
        Key::new(self.inner.expr_jsx_fragment(
            span,
            (opening_fragment).raw,
            (children).raw,
            (closing_fragment).raw,
        ))
    }
    #[inline(always)]
    pub fn binding_pattern_binding_identifier(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, BindingPattern> {
        Key::new(
            self.inner
                .binding_pattern_binding_identifier(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn binding_pattern_simple_assignment_target_identifier_reference(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, BindingPattern> {
        Key::new(
            self.inner
                .binding_pattern_simple_assignment_target_identifier_reference(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn binding_pattern_simple_assignment_target_member_expression(
        &mut self,
        span: Span,
        object: Key<'id, Expr>,
        property: Key<'id, PropertyKey>,
        computed: bool,
        optional: bool,
    ) -> Key<'id, BindingPattern> {
        Key::new(
            self.inner
                .binding_pattern_simple_assignment_target_member_expression(
                    span,
                    (object).raw,
                    (property).raw,
                    computed,
                    optional,
                ),
        )
    }
    #[inline(always)]
    pub fn binding_pattern_simple_assignment_target_ts_as_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, BindingPattern> {
        Key::new(
            self.inner
                .binding_pattern_simple_assignment_target_ts_as_expression(
                    span,
                    (expression).raw,
                    (type_annotation).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn binding_pattern_simple_assignment_target_ts_satisfies_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, BindingPattern> {
        Key::new(
            self.inner
                .binding_pattern_simple_assignment_target_ts_satisfies_expression(
                    span,
                    (expression).raw,
                    (type_annotation).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn binding_pattern_simple_assignment_target_ts_type_assertion(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
        expression: Key<'id, Expr>,
    ) -> Key<'id, BindingPattern> {
        Key::new(
            self.inner
                .binding_pattern_simple_assignment_target_ts_type_assertion(
                    span,
                    (type_annotation).raw,
                    (expression).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn binding_pattern_simple_assignment_target_ts_non_null_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, BindingPattern> {
        Key::new(
            self.inner
                .binding_pattern_simple_assignment_target_ts_non_null_expression(
                    span,
                    (expression).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn binding_pattern_assignment_pattern(
        &mut self,
        span: Span,
        left: Key<'id, BindingPattern>,
        right: Key<'id, Expr>,
    ) -> Key<'id, BindingPattern> {
        Key::new(
            self.inner
                .binding_pattern_assignment_pattern(span, (left).raw, (right).raw),
        )
    }
    #[inline(always)]
    pub fn binding_pattern_binding_rest_element(
        &mut self,
        span: Span,
        argument: Key<'id, BindingPattern>,
    ) -> Key<'id, BindingPattern> {
        Key::new(
            self.inner
                .binding_pattern_binding_rest_element(span, (argument).raw),
        )
    }
    #[inline(always)]
    pub fn binding_pattern_array_pattern(
        &mut self,
        span: Span,
        elements: Key<'id, SubRange<Option<BindingPattern>>>,
        rest: Option<Key<'id, BindingRestElement>>,
    ) -> Key<'id, BindingPattern> {
        Key::new(self.inner.binding_pattern_array_pattern(
            span,
            (elements).raw,
            (rest).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn binding_pattern_object_pattern(
        &mut self,
        span: Span,
        properties: Key<'id, SubRange<BindingProperty>>,
        rest: Option<Key<'id, BindingRestElement>>,
    ) -> Key<'id, BindingPattern> {
        Key::new(self.inner.binding_pattern_object_pattern(
            span,
            (properties).raw,
            (rest).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn assignment_target_simple_assignment_target_identifier_reference(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, AssignmentTarget> {
        Key::new(
            self.inner
                .assignment_target_simple_assignment_target_identifier_reference(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn assignment_target_simple_assignment_target_member_expression(
        &mut self,
        span: Span,
        object: Key<'id, Expr>,
        property: Key<'id, PropertyKey>,
        computed: bool,
        optional: bool,
    ) -> Key<'id, AssignmentTarget> {
        Key::new(
            self.inner
                .assignment_target_simple_assignment_target_member_expression(
                    span,
                    (object).raw,
                    (property).raw,
                    computed,
                    optional,
                ),
        )
    }
    #[inline(always)]
    pub fn assignment_target_simple_assignment_target_ts_as_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, AssignmentTarget> {
        Key::new(
            self.inner
                .assignment_target_simple_assignment_target_ts_as_expression(
                    span,
                    (expression).raw,
                    (type_annotation).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn assignment_target_simple_assignment_target_ts_satisfies_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, AssignmentTarget> {
        Key::new(
            self.inner
                .assignment_target_simple_assignment_target_ts_satisfies_expression(
                    span,
                    (expression).raw,
                    (type_annotation).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn assignment_target_simple_assignment_target_ts_type_assertion(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
        expression: Key<'id, Expr>,
    ) -> Key<'id, AssignmentTarget> {
        Key::new(
            self.inner
                .assignment_target_simple_assignment_target_ts_type_assertion(
                    span,
                    (type_annotation).raw,
                    (expression).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn assignment_target_simple_assignment_target_ts_non_null_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, AssignmentTarget> {
        Key::new(
            self.inner
                .assignment_target_simple_assignment_target_ts_non_null_expression(
                    span,
                    (expression).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn assignment_target_array_pattern(
        &mut self,
        span: Span,
        elements: Key<'id, SubRange<Option<BindingPattern>>>,
        rest: Option<Key<'id, BindingRestElement>>,
    ) -> Key<'id, AssignmentTarget> {
        Key::new(self.inner.assignment_target_array_pattern(
            span,
            (elements).raw,
            (rest).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn assignment_target_object_pattern(
        &mut self,
        span: Span,
        properties: Key<'id, SubRange<BindingProperty>>,
        rest: Option<Key<'id, BindingRestElement>>,
    ) -> Key<'id, AssignmentTarget> {
        Key::new(self.inner.assignment_target_object_pattern(
            span,
            (properties).raw,
            (rest).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn simple_assignment_target_identifier_reference(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, SimpleAssignmentTarget> {
        Key::new(
            self.inner
                .simple_assignment_target_identifier_reference(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn simple_assignment_target_member_expression(
        &mut self,
        span: Span,
        object: Key<'id, Expr>,
        property: Key<'id, PropertyKey>,
        computed: bool,
        optional: bool,
    ) -> Key<'id, SimpleAssignmentTarget> {
        Key::new(self.inner.simple_assignment_target_member_expression(
            span,
            (object).raw,
            (property).raw,
            computed,
            optional,
        ))
    }
    #[inline(always)]
    pub fn simple_assignment_target_ts_as_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, SimpleAssignmentTarget> {
        Key::new(self.inner.simple_assignment_target_ts_as_expression(
            span,
            (expression).raw,
            (type_annotation).raw,
        ))
    }
    #[inline(always)]
    pub fn simple_assignment_target_ts_satisfies_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, SimpleAssignmentTarget> {
        Key::new(self.inner.simple_assignment_target_ts_satisfies_expression(
            span,
            (expression).raw,
            (type_annotation).raw,
        ))
    }
    #[inline(always)]
    pub fn simple_assignment_target_ts_type_assertion(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
        expression: Key<'id, Expr>,
    ) -> Key<'id, SimpleAssignmentTarget> {
        Key::new(self.inner.simple_assignment_target_ts_type_assertion(
            span,
            (type_annotation).raw,
            (expression).raw,
        ))
    }
    #[inline(always)]
    pub fn simple_assignment_target_ts_non_null_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, SimpleAssignmentTarget> {
        Key::new(
            self.inner
                .simple_assignment_target_ts_non_null_expression(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn property_key_identifier_name(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_identifier_name(span, (name).raw))
    }
    #[inline(always)]
    pub fn property_key_expr_identifier_reference(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, PropertyKey> {
        Key::new(
            self.inner
                .property_key_expr_identifier_reference(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn property_key_expr_this_expression(&mut self, span: Span) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_this_expression(span))
    }
    #[inline(always)]
    pub fn property_key_expr_super(&mut self, span: Span) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_super(span))
    }
    #[inline(always)]
    pub fn property_key_expr_meta_property(
        &mut self,
        span: Span,
        meta: Key<'id, IdentifierName>,
        property: Key<'id, IdentifierName>,
    ) -> Key<'id, PropertyKey> {
        Key::new(
            self.inner
                .property_key_expr_meta_property(span, (meta).raw, (property).raw),
        )
    }
    #[inline(always)]
    pub fn property_key_expr_string_literal(
        &mut self,
        span: Span,
        value: Key<'id, AstWtf8>,
        raw: Key<'id, AstUtf8>,
    ) -> Key<'id, PropertyKey> {
        Key::new(
            self.inner
                .property_key_expr_string_literal(span, (value).raw, (raw).raw),
        )
    }
    #[inline(always)]
    pub fn property_key_expr_numeric_literal(
        &mut self,
        span: Span,
        value: f64,
        raw: Option<Key<'id, AstUtf8>>,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_numeric_literal(
            span,
            value,
            (raw).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn property_key_expr_big_int_literal(
        &mut self,
        span: Span,
        raw: Key<'id, AstUtf8>,
    ) -> Key<'id, PropertyKey> {
        Key::new(
            self.inner
                .property_key_expr_big_int_literal(span, (raw).raw),
        )
    }
    #[inline(always)]
    pub fn property_key_expr_boolean_literal(
        &mut self,
        span: Span,
        value: bool,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_boolean_literal(span, value))
    }
    #[inline(always)]
    pub fn property_key_expr_null_literal(&mut self, span: Span) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_null_literal(span))
    }
    #[inline(always)]
    pub fn property_key_expr_reg_exp_literal(
        &mut self,
        span: Span,
        pattern: Key<'id, AstUtf8>,
        flags: Key<'id, AstUtf8>,
    ) -> Key<'id, PropertyKey> {
        Key::new(
            self.inner
                .property_key_expr_reg_exp_literal(span, (pattern).raw, (flags).raw),
        )
    }
    #[inline(always)]
    pub fn property_key_expr_template_literal(
        &mut self,
        span: Span,
        quasis: Key<'id, SubRange<TemplateElement>>,
        expressions: Key<'id, SubRange<Expr>>,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_template_literal(
            span,
            (quasis).raw,
            (expressions).raw,
        ))
    }
    #[inline(always)]
    pub fn property_key_expr_binary_expression(
        &mut self,
        span: Span,
        left: Key<'id, Expr>,
        right: Key<'id, Expr>,
        operator: BinaryOperator,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_binary_expression(
            span,
            (left).raw,
            (right).raw,
            operator,
        ))
    }
    #[inline(always)]
    pub fn property_key_expr_logical_expression(
        &mut self,
        span: Span,
        left: Key<'id, Expr>,
        right: Key<'id, Expr>,
        operator: LogicalOperator,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_logical_expression(
            span,
            (left).raw,
            (right).raw,
            operator,
        ))
    }
    #[inline(always)]
    pub fn property_key_expr_unary_expression(
        &mut self,
        span: Span,
        argument: Key<'id, Expr>,
        operator: UnaryOperator,
    ) -> Key<'id, PropertyKey> {
        Key::new(
            self.inner
                .property_key_expr_unary_expression(span, (argument).raw, operator),
        )
    }
    #[inline(always)]
    pub fn property_key_expr_update_expression(
        &mut self,
        span: Span,
        argument: Key<'id, SimpleAssignmentTarget>,
        operator: UpdateOperator,
        prefix: bool,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_update_expression(
            span,
            (argument).raw,
            operator,
            prefix,
        ))
    }
    #[inline(always)]
    pub fn property_key_expr_assignment_expression(
        &mut self,
        span: Span,
        left: Key<'id, AssignmentTarget>,
        right: Key<'id, Expr>,
        operator: AssignmentOperator,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_assignment_expression(
            span,
            (left).raw,
            (right).raw,
            operator,
        ))
    }
    #[inline(always)]
    pub fn property_key_expr_conditional_expression(
        &mut self,
        span: Span,
        test: Key<'id, Expr>,
        consequent: Key<'id, Expr>,
        alternate: Key<'id, Expr>,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_conditional_expression(
            span,
            (test).raw,
            (consequent).raw,
            (alternate).raw,
        ))
    }
    #[inline(always)]
    pub fn property_key_expr_sequence_expression(
        &mut self,
        span: Span,
        expressions: Key<'id, SubRange<Expr>>,
    ) -> Key<'id, PropertyKey> {
        Key::new(
            self.inner
                .property_key_expr_sequence_expression(span, (expressions).raw),
        )
    }
    #[inline(always)]
    pub fn property_key_expr_member_expression(
        &mut self,
        span: Span,
        object: Key<'id, Expr>,
        property: Key<'id, PropertyKey>,
        computed: bool,
        optional: bool,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_member_expression(
            span,
            (object).raw,
            (property).raw,
            computed,
            optional,
        ))
    }
    #[inline(always)]
    pub fn property_key_expr_call_expression(
        &mut self,
        span: Span,
        callee: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        arguments: Key<'id, SubRange<Argument>>,
        optional: bool,
        pure: bool,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_call_expression(
            span,
            (callee).raw,
            (type_arguments).map(Key::into_raw),
            (arguments).raw,
            optional,
            pure,
        ))
    }
    #[inline(always)]
    pub fn property_key_expr_chain_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, PropertyKey> {
        Key::new(
            self.inner
                .property_key_expr_chain_expression(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn property_key_expr_new_expression(
        &mut self,
        span: Span,
        callee: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        arguments: Key<'id, SubRange<Argument>>,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_new_expression(
            span,
            (callee).raw,
            (type_arguments).map(Key::into_raw),
            (arguments).raw,
        ))
    }
    #[inline(always)]
    pub fn property_key_expr_tagged_template_expression(
        &mut self,
        span: Span,
        tag: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        quasi: Key<'id, TemplateLiteral>,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_tagged_template_expression(
            span,
            (tag).raw,
            (type_arguments).map(Key::into_raw),
            (quasi).raw,
        ))
    }
    #[inline(always)]
    pub fn property_key_expr_arrow_function_expression(
        &mut self,
        span: Span,
        expression: bool,
        r#async: bool,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        body: Key<'id, ArrowFunctionBody>,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_arrow_function_expression(
            span,
            expression,
            r#async,
            (type_parameters).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
            (body).raw,
        ))
    }
    #[inline(always)]
    pub fn property_key_expr_array_expression(
        &mut self,
        span: Span,
        elements: Key<'id, SubRange<Option<Argument>>>,
    ) -> Key<'id, PropertyKey> {
        Key::new(
            self.inner
                .property_key_expr_array_expression(span, (elements).raw),
        )
    }
    #[inline(always)]
    pub fn property_key_expr_object_expression(
        &mut self,
        span: Span,
        properties: Key<'id, SubRange<ObjectPropertyKind>>,
    ) -> Key<'id, PropertyKey> {
        Key::new(
            self.inner
                .property_key_expr_object_expression(span, (properties).raw),
        )
    }
    #[inline(always)]
    pub fn property_key_expr_parenthesized_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, PropertyKey> {
        Key::new(
            self.inner
                .property_key_expr_parenthesized_expression(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn property_key_expr_function(
        &mut self,
        span: Span,
        function_type: FunctionType,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        this_param: Option<Key<'id, TsThisParameter>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        body: Key<'id, FunctionBody>,
        generator: bool,
        r#async: bool,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_function(
            span,
            function_type,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (this_param).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
            (body).raw,
            generator,
            r#async,
        ))
    }
    #[inline(always)]
    pub fn property_key_expr_class(
        &mut self,
        span: Span,
        class_type: ClassType,
        decorators: Key<'id, SubRange<Decorator>>,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        super_class: Option<Key<'id, Expr>>,
        super_type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        implements: Key<'id, SubRange<TsClassImplements>>,
        body: Key<'id, ClassBody>,
        r#abstract: bool,
        declare: bool,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_class(
            span,
            class_type,
            (decorators).raw,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (super_class).map(Key::into_raw),
            (super_type_arguments).map(Key::into_raw),
            (implements).raw,
            (body).raw,
            r#abstract,
            declare,
        ))
    }
    #[inline(always)]
    pub fn property_key_expr_import_expression(
        &mut self,
        span: Span,
        source: Key<'id, Expr>,
        options: Option<Key<'id, Expr>>,
        phase: Option<ImportPhase>,
        sync: bool,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_import_expression(
            span,
            (source).raw,
            (options).map(Key::into_raw),
            phase,
            sync,
        ))
    }
    #[inline(always)]
    pub fn property_key_expr_await_expression(
        &mut self,
        span: Span,
        argument: Key<'id, Expr>,
    ) -> Key<'id, PropertyKey> {
        Key::new(
            self.inner
                .property_key_expr_await_expression(span, (argument).raw),
        )
    }
    #[inline(always)]
    pub fn property_key_expr_yield_expression(
        &mut self,
        span: Span,
        argument: Option<Key<'id, Expr>>,
        delegate: bool,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_yield_expression(
            span,
            (argument).map(Key::into_raw),
            delegate,
        ))
    }
    #[inline(always)]
    pub fn property_key_expr_private_identifier(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, PropertyKey> {
        Key::new(
            self.inner
                .property_key_expr_private_identifier(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn property_key_expr_ts_as_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_ts_as_expression(
            span,
            (expression).raw,
            (type_annotation).raw,
        ))
    }
    #[inline(always)]
    pub fn property_key_expr_ts_satisfies_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_ts_satisfies_expression(
            span,
            (expression).raw,
            (type_annotation).raw,
        ))
    }
    #[inline(always)]
    pub fn property_key_expr_ts_type_assertion(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
        expression: Key<'id, Expr>,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_ts_type_assertion(
            span,
            (type_annotation).raw,
            (expression).raw,
        ))
    }
    #[inline(always)]
    pub fn property_key_expr_ts_non_null_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, PropertyKey> {
        Key::new(
            self.inner
                .property_key_expr_ts_non_null_expression(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn property_key_expr_ts_instantiation_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_arguments: Key<'id, TsTypeParameterInstantiation>,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_ts_instantiation_expression(
            span,
            (expression).raw,
            (type_arguments).raw,
        ))
    }
    #[inline(always)]
    pub fn property_key_expr_jsx_element(
        &mut self,
        span: Span,
        opening_element: Key<'id, JsxOpeningElement>,
        children: Key<'id, SubRange<JsxChild>>,
        closing_element: Option<Key<'id, JsxClosingElement>>,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_jsx_element(
            span,
            (opening_element).raw,
            (children).raw,
            (closing_element).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn property_key_expr_jsx_fragment(
        &mut self,
        span: Span,
        opening_fragment: Key<'id, JsxOpeningFragment>,
        children: Key<'id, SubRange<JsxChild>>,
        closing_fragment: Key<'id, JsxClosingFragment>,
    ) -> Key<'id, PropertyKey> {
        Key::new(self.inner.property_key_expr_jsx_fragment(
            span,
            (opening_fragment).raw,
            (children).raw,
            (closing_fragment).raw,
        ))
    }
    #[inline(always)]
    pub fn module_export_name_identifier_name(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, ModuleExportName> {
        Key::new(
            self.inner
                .module_export_name_identifier_name(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn module_export_name_string_literal(
        &mut self,
        span: Span,
        value: Key<'id, AstWtf8>,
        raw: Key<'id, AstUtf8>,
    ) -> Key<'id, ModuleExportName> {
        Key::new(
            self.inner
                .module_export_name_string_literal(span, (value).raw, (raw).raw),
        )
    }
    #[inline(always)]
    pub fn argument_expr_identifier_reference(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, Argument> {
        Key::new(
            self.inner
                .argument_expr_identifier_reference(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn argument_expr_this_expression(&mut self, span: Span) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_this_expression(span))
    }
    #[inline(always)]
    pub fn argument_expr_super(&mut self, span: Span) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_super(span))
    }
    #[inline(always)]
    pub fn argument_expr_meta_property(
        &mut self,
        span: Span,
        meta: Key<'id, IdentifierName>,
        property: Key<'id, IdentifierName>,
    ) -> Key<'id, Argument> {
        Key::new(
            self.inner
                .argument_expr_meta_property(span, (meta).raw, (property).raw),
        )
    }
    #[inline(always)]
    pub fn argument_expr_string_literal(
        &mut self,
        span: Span,
        value: Key<'id, AstWtf8>,
        raw: Key<'id, AstUtf8>,
    ) -> Key<'id, Argument> {
        Key::new(
            self.inner
                .argument_expr_string_literal(span, (value).raw, (raw).raw),
        )
    }
    #[inline(always)]
    pub fn argument_expr_numeric_literal(
        &mut self,
        span: Span,
        value: f64,
        raw: Option<Key<'id, AstUtf8>>,
    ) -> Key<'id, Argument> {
        Key::new(
            self.inner
                .argument_expr_numeric_literal(span, value, (raw).map(Key::into_raw)),
        )
    }
    #[inline(always)]
    pub fn argument_expr_big_int_literal(
        &mut self,
        span: Span,
        raw: Key<'id, AstUtf8>,
    ) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_big_int_literal(span, (raw).raw))
    }
    #[inline(always)]
    pub fn argument_expr_boolean_literal(&mut self, span: Span, value: bool) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_boolean_literal(span, value))
    }
    #[inline(always)]
    pub fn argument_expr_null_literal(&mut self, span: Span) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_null_literal(span))
    }
    #[inline(always)]
    pub fn argument_expr_reg_exp_literal(
        &mut self,
        span: Span,
        pattern: Key<'id, AstUtf8>,
        flags: Key<'id, AstUtf8>,
    ) -> Key<'id, Argument> {
        Key::new(
            self.inner
                .argument_expr_reg_exp_literal(span, (pattern).raw, (flags).raw),
        )
    }
    #[inline(always)]
    pub fn argument_expr_template_literal(
        &mut self,
        span: Span,
        quasis: Key<'id, SubRange<TemplateElement>>,
        expressions: Key<'id, SubRange<Expr>>,
    ) -> Key<'id, Argument> {
        Key::new(
            self.inner
                .argument_expr_template_literal(span, (quasis).raw, (expressions).raw),
        )
    }
    #[inline(always)]
    pub fn argument_expr_binary_expression(
        &mut self,
        span: Span,
        left: Key<'id, Expr>,
        right: Key<'id, Expr>,
        operator: BinaryOperator,
    ) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_binary_expression(
            span,
            (left).raw,
            (right).raw,
            operator,
        ))
    }
    #[inline(always)]
    pub fn argument_expr_logical_expression(
        &mut self,
        span: Span,
        left: Key<'id, Expr>,
        right: Key<'id, Expr>,
        operator: LogicalOperator,
    ) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_logical_expression(
            span,
            (left).raw,
            (right).raw,
            operator,
        ))
    }
    #[inline(always)]
    pub fn argument_expr_unary_expression(
        &mut self,
        span: Span,
        argument: Key<'id, Expr>,
        operator: UnaryOperator,
    ) -> Key<'id, Argument> {
        Key::new(
            self.inner
                .argument_expr_unary_expression(span, (argument).raw, operator),
        )
    }
    #[inline(always)]
    pub fn argument_expr_update_expression(
        &mut self,
        span: Span,
        argument: Key<'id, SimpleAssignmentTarget>,
        operator: UpdateOperator,
        prefix: bool,
    ) -> Key<'id, Argument> {
        Key::new(
            self.inner
                .argument_expr_update_expression(span, (argument).raw, operator, prefix),
        )
    }
    #[inline(always)]
    pub fn argument_expr_assignment_expression(
        &mut self,
        span: Span,
        left: Key<'id, AssignmentTarget>,
        right: Key<'id, Expr>,
        operator: AssignmentOperator,
    ) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_assignment_expression(
            span,
            (left).raw,
            (right).raw,
            operator,
        ))
    }
    #[inline(always)]
    pub fn argument_expr_conditional_expression(
        &mut self,
        span: Span,
        test: Key<'id, Expr>,
        consequent: Key<'id, Expr>,
        alternate: Key<'id, Expr>,
    ) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_conditional_expression(
            span,
            (test).raw,
            (consequent).raw,
            (alternate).raw,
        ))
    }
    #[inline(always)]
    pub fn argument_expr_sequence_expression(
        &mut self,
        span: Span,
        expressions: Key<'id, SubRange<Expr>>,
    ) -> Key<'id, Argument> {
        Key::new(
            self.inner
                .argument_expr_sequence_expression(span, (expressions).raw),
        )
    }
    #[inline(always)]
    pub fn argument_expr_member_expression(
        &mut self,
        span: Span,
        object: Key<'id, Expr>,
        property: Key<'id, PropertyKey>,
        computed: bool,
        optional: bool,
    ) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_member_expression(
            span,
            (object).raw,
            (property).raw,
            computed,
            optional,
        ))
    }
    #[inline(always)]
    pub fn argument_expr_call_expression(
        &mut self,
        span: Span,
        callee: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        arguments: Key<'id, SubRange<Argument>>,
        optional: bool,
        pure: bool,
    ) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_call_expression(
            span,
            (callee).raw,
            (type_arguments).map(Key::into_raw),
            (arguments).raw,
            optional,
            pure,
        ))
    }
    #[inline(always)]
    pub fn argument_expr_chain_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, Argument> {
        Key::new(
            self.inner
                .argument_expr_chain_expression(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn argument_expr_new_expression(
        &mut self,
        span: Span,
        callee: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        arguments: Key<'id, SubRange<Argument>>,
    ) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_new_expression(
            span,
            (callee).raw,
            (type_arguments).map(Key::into_raw),
            (arguments).raw,
        ))
    }
    #[inline(always)]
    pub fn argument_expr_tagged_template_expression(
        &mut self,
        span: Span,
        tag: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        quasi: Key<'id, TemplateLiteral>,
    ) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_tagged_template_expression(
            span,
            (tag).raw,
            (type_arguments).map(Key::into_raw),
            (quasi).raw,
        ))
    }
    #[inline(always)]
    pub fn argument_expr_arrow_function_expression(
        &mut self,
        span: Span,
        expression: bool,
        r#async: bool,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        body: Key<'id, ArrowFunctionBody>,
    ) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_arrow_function_expression(
            span,
            expression,
            r#async,
            (type_parameters).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
            (body).raw,
        ))
    }
    #[inline(always)]
    pub fn argument_expr_array_expression(
        &mut self,
        span: Span,
        elements: Key<'id, SubRange<Option<Argument>>>,
    ) -> Key<'id, Argument> {
        Key::new(
            self.inner
                .argument_expr_array_expression(span, (elements).raw),
        )
    }
    #[inline(always)]
    pub fn argument_expr_object_expression(
        &mut self,
        span: Span,
        properties: Key<'id, SubRange<ObjectPropertyKind>>,
    ) -> Key<'id, Argument> {
        Key::new(
            self.inner
                .argument_expr_object_expression(span, (properties).raw),
        )
    }
    #[inline(always)]
    pub fn argument_expr_parenthesized_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, Argument> {
        Key::new(
            self.inner
                .argument_expr_parenthesized_expression(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn argument_expr_function(
        &mut self,
        span: Span,
        function_type: FunctionType,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        this_param: Option<Key<'id, TsThisParameter>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        body: Key<'id, FunctionBody>,
        generator: bool,
        r#async: bool,
    ) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_function(
            span,
            function_type,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (this_param).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
            (body).raw,
            generator,
            r#async,
        ))
    }
    #[inline(always)]
    pub fn argument_expr_class(
        &mut self,
        span: Span,
        class_type: ClassType,
        decorators: Key<'id, SubRange<Decorator>>,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        super_class: Option<Key<'id, Expr>>,
        super_type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        implements: Key<'id, SubRange<TsClassImplements>>,
        body: Key<'id, ClassBody>,
        r#abstract: bool,
        declare: bool,
    ) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_class(
            span,
            class_type,
            (decorators).raw,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (super_class).map(Key::into_raw),
            (super_type_arguments).map(Key::into_raw),
            (implements).raw,
            (body).raw,
            r#abstract,
            declare,
        ))
    }
    #[inline(always)]
    pub fn argument_expr_import_expression(
        &mut self,
        span: Span,
        source: Key<'id, Expr>,
        options: Option<Key<'id, Expr>>,
        phase: Option<ImportPhase>,
        sync: bool,
    ) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_import_expression(
            span,
            (source).raw,
            (options).map(Key::into_raw),
            phase,
            sync,
        ))
    }
    #[inline(always)]
    pub fn argument_expr_await_expression(
        &mut self,
        span: Span,
        argument: Key<'id, Expr>,
    ) -> Key<'id, Argument> {
        Key::new(
            self.inner
                .argument_expr_await_expression(span, (argument).raw),
        )
    }
    #[inline(always)]
    pub fn argument_expr_yield_expression(
        &mut self,
        span: Span,
        argument: Option<Key<'id, Expr>>,
        delegate: bool,
    ) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_yield_expression(
            span,
            (argument).map(Key::into_raw),
            delegate,
        ))
    }
    #[inline(always)]
    pub fn argument_expr_private_identifier(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, Argument> {
        Key::new(
            self.inner
                .argument_expr_private_identifier(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn argument_expr_ts_as_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_ts_as_expression(
            span,
            (expression).raw,
            (type_annotation).raw,
        ))
    }
    #[inline(always)]
    pub fn argument_expr_ts_satisfies_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_ts_satisfies_expression(
            span,
            (expression).raw,
            (type_annotation).raw,
        ))
    }
    #[inline(always)]
    pub fn argument_expr_ts_type_assertion(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
        expression: Key<'id, Expr>,
    ) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_ts_type_assertion(
            span,
            (type_annotation).raw,
            (expression).raw,
        ))
    }
    #[inline(always)]
    pub fn argument_expr_ts_non_null_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, Argument> {
        Key::new(
            self.inner
                .argument_expr_ts_non_null_expression(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn argument_expr_ts_instantiation_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_arguments: Key<'id, TsTypeParameterInstantiation>,
    ) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_ts_instantiation_expression(
            span,
            (expression).raw,
            (type_arguments).raw,
        ))
    }
    #[inline(always)]
    pub fn argument_expr_jsx_element(
        &mut self,
        span: Span,
        opening_element: Key<'id, JsxOpeningElement>,
        children: Key<'id, SubRange<JsxChild>>,
        closing_element: Option<Key<'id, JsxClosingElement>>,
    ) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_jsx_element(
            span,
            (opening_element).raw,
            (children).raw,
            (closing_element).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn argument_expr_jsx_fragment(
        &mut self,
        span: Span,
        opening_fragment: Key<'id, JsxOpeningFragment>,
        children: Key<'id, SubRange<JsxChild>>,
        closing_fragment: Key<'id, JsxClosingFragment>,
    ) -> Key<'id, Argument> {
        Key::new(self.inner.argument_expr_jsx_fragment(
            span,
            (opening_fragment).raw,
            (children).raw,
            (closing_fragment).raw,
        ))
    }
    #[inline(always)]
    pub fn argument_spread_element(
        &mut self,
        span: Span,
        argument: Key<'id, Expr>,
    ) -> Key<'id, Argument> {
        Key::new(self.inner.argument_spread_element(span, (argument).raw))
    }
    #[inline(always)]
    pub fn object_property_kind_object_property(
        &mut self,
        span: Span,
        key: Key<'id, PropertyKey>,
        value: Key<'id, Expr>,
        kind: PropertyKind,
        method: bool,
        shorthand: bool,
        computed: bool,
    ) -> Key<'id, ObjectPropertyKind> {
        Key::new(self.inner.object_property_kind_object_property(
            span,
            (key).raw,
            (value).raw,
            kind,
            method,
            shorthand,
            computed,
        ))
    }
    #[inline(always)]
    pub fn object_property_kind_spread_element(
        &mut self,
        span: Span,
        argument: Key<'id, Expr>,
    ) -> Key<'id, ObjectPropertyKind> {
        Key::new(
            self.inner
                .object_property_kind_spread_element(span, (argument).raw),
        )
    }
    #[inline(always)]
    pub fn for_statement_init_variable_declaration(
        &mut self,
        span: Span,
        kind: VariableKind,
        declarators: Key<'id, SubRange<VariableDeclarator>>,
        declare: bool,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_variable_declaration(
            span,
            kind,
            (declarators).raw,
            declare,
        ))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_identifier_reference(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(
            self.inner
                .for_statement_init_expr_identifier_reference(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn for_statement_init_expr_this_expression(
        &mut self,
        span: Span,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_this_expression(span))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_super(&mut self, span: Span) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_super(span))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_meta_property(
        &mut self,
        span: Span,
        meta: Key<'id, IdentifierName>,
        property: Key<'id, IdentifierName>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(
            self.inner
                .for_statement_init_expr_meta_property(span, (meta).raw, (property).raw),
        )
    }
    #[inline(always)]
    pub fn for_statement_init_expr_string_literal(
        &mut self,
        span: Span,
        value: Key<'id, AstWtf8>,
        raw: Key<'id, AstUtf8>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(
            self.inner
                .for_statement_init_expr_string_literal(span, (value).raw, (raw).raw),
        )
    }
    #[inline(always)]
    pub fn for_statement_init_expr_numeric_literal(
        &mut self,
        span: Span,
        value: f64,
        raw: Option<Key<'id, AstUtf8>>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_numeric_literal(
            span,
            value,
            (raw).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_big_int_literal(
        &mut self,
        span: Span,
        raw: Key<'id, AstUtf8>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(
            self.inner
                .for_statement_init_expr_big_int_literal(span, (raw).raw),
        )
    }
    #[inline(always)]
    pub fn for_statement_init_expr_boolean_literal(
        &mut self,
        span: Span,
        value: bool,
    ) -> Key<'id, ForStatementInit> {
        Key::new(
            self.inner
                .for_statement_init_expr_boolean_literal(span, value),
        )
    }
    #[inline(always)]
    pub fn for_statement_init_expr_null_literal(
        &mut self,
        span: Span,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_null_literal(span))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_reg_exp_literal(
        &mut self,
        span: Span,
        pattern: Key<'id, AstUtf8>,
        flags: Key<'id, AstUtf8>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_reg_exp_literal(
            span,
            (pattern).raw,
            (flags).raw,
        ))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_template_literal(
        &mut self,
        span: Span,
        quasis: Key<'id, SubRange<TemplateElement>>,
        expressions: Key<'id, SubRange<Expr>>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_template_literal(
            span,
            (quasis).raw,
            (expressions).raw,
        ))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_binary_expression(
        &mut self,
        span: Span,
        left: Key<'id, Expr>,
        right: Key<'id, Expr>,
        operator: BinaryOperator,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_binary_expression(
            span,
            (left).raw,
            (right).raw,
            operator,
        ))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_logical_expression(
        &mut self,
        span: Span,
        left: Key<'id, Expr>,
        right: Key<'id, Expr>,
        operator: LogicalOperator,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_logical_expression(
            span,
            (left).raw,
            (right).raw,
            operator,
        ))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_unary_expression(
        &mut self,
        span: Span,
        argument: Key<'id, Expr>,
        operator: UnaryOperator,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_unary_expression(
            span,
            (argument).raw,
            operator,
        ))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_update_expression(
        &mut self,
        span: Span,
        argument: Key<'id, SimpleAssignmentTarget>,
        operator: UpdateOperator,
        prefix: bool,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_update_expression(
            span,
            (argument).raw,
            operator,
            prefix,
        ))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_assignment_expression(
        &mut self,
        span: Span,
        left: Key<'id, AssignmentTarget>,
        right: Key<'id, Expr>,
        operator: AssignmentOperator,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_assignment_expression(
            span,
            (left).raw,
            (right).raw,
            operator,
        ))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_conditional_expression(
        &mut self,
        span: Span,
        test: Key<'id, Expr>,
        consequent: Key<'id, Expr>,
        alternate: Key<'id, Expr>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_conditional_expression(
            span,
            (test).raw,
            (consequent).raw,
            (alternate).raw,
        ))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_sequence_expression(
        &mut self,
        span: Span,
        expressions: Key<'id, SubRange<Expr>>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(
            self.inner
                .for_statement_init_expr_sequence_expression(span, (expressions).raw),
        )
    }
    #[inline(always)]
    pub fn for_statement_init_expr_member_expression(
        &mut self,
        span: Span,
        object: Key<'id, Expr>,
        property: Key<'id, PropertyKey>,
        computed: bool,
        optional: bool,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_member_expression(
            span,
            (object).raw,
            (property).raw,
            computed,
            optional,
        ))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_call_expression(
        &mut self,
        span: Span,
        callee: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        arguments: Key<'id, SubRange<Argument>>,
        optional: bool,
        pure: bool,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_call_expression(
            span,
            (callee).raw,
            (type_arguments).map(Key::into_raw),
            (arguments).raw,
            optional,
            pure,
        ))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_chain_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(
            self.inner
                .for_statement_init_expr_chain_expression(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn for_statement_init_expr_new_expression(
        &mut self,
        span: Span,
        callee: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        arguments: Key<'id, SubRange<Argument>>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_new_expression(
            span,
            (callee).raw,
            (type_arguments).map(Key::into_raw),
            (arguments).raw,
        ))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_tagged_template_expression(
        &mut self,
        span: Span,
        tag: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        quasi: Key<'id, TemplateLiteral>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(
            self.inner
                .for_statement_init_expr_tagged_template_expression(
                    span,
                    (tag).raw,
                    (type_arguments).map(Key::into_raw),
                    (quasi).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn for_statement_init_expr_arrow_function_expression(
        &mut self,
        span: Span,
        expression: bool,
        r#async: bool,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        body: Key<'id, ArrowFunctionBody>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(
            self.inner
                .for_statement_init_expr_arrow_function_expression(
                    span,
                    expression,
                    r#async,
                    (type_parameters).map(Key::into_raw),
                    (params).raw,
                    (return_type).map(Key::into_raw),
                    (body).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn for_statement_init_expr_array_expression(
        &mut self,
        span: Span,
        elements: Key<'id, SubRange<Option<Argument>>>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(
            self.inner
                .for_statement_init_expr_array_expression(span, (elements).raw),
        )
    }
    #[inline(always)]
    pub fn for_statement_init_expr_object_expression(
        &mut self,
        span: Span,
        properties: Key<'id, SubRange<ObjectPropertyKind>>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(
            self.inner
                .for_statement_init_expr_object_expression(span, (properties).raw),
        )
    }
    #[inline(always)]
    pub fn for_statement_init_expr_parenthesized_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(
            self.inner
                .for_statement_init_expr_parenthesized_expression(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn for_statement_init_expr_function(
        &mut self,
        span: Span,
        function_type: FunctionType,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        this_param: Option<Key<'id, TsThisParameter>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        body: Key<'id, FunctionBody>,
        generator: bool,
        r#async: bool,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_function(
            span,
            function_type,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (this_param).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
            (body).raw,
            generator,
            r#async,
        ))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_class(
        &mut self,
        span: Span,
        class_type: ClassType,
        decorators: Key<'id, SubRange<Decorator>>,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        super_class: Option<Key<'id, Expr>>,
        super_type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        implements: Key<'id, SubRange<TsClassImplements>>,
        body: Key<'id, ClassBody>,
        r#abstract: bool,
        declare: bool,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_class(
            span,
            class_type,
            (decorators).raw,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (super_class).map(Key::into_raw),
            (super_type_arguments).map(Key::into_raw),
            (implements).raw,
            (body).raw,
            r#abstract,
            declare,
        ))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_import_expression(
        &mut self,
        span: Span,
        source: Key<'id, Expr>,
        options: Option<Key<'id, Expr>>,
        phase: Option<ImportPhase>,
        sync: bool,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_import_expression(
            span,
            (source).raw,
            (options).map(Key::into_raw),
            phase,
            sync,
        ))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_await_expression(
        &mut self,
        span: Span,
        argument: Key<'id, Expr>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(
            self.inner
                .for_statement_init_expr_await_expression(span, (argument).raw),
        )
    }
    #[inline(always)]
    pub fn for_statement_init_expr_yield_expression(
        &mut self,
        span: Span,
        argument: Option<Key<'id, Expr>>,
        delegate: bool,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_yield_expression(
            span,
            (argument).map(Key::into_raw),
            delegate,
        ))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_private_identifier(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(
            self.inner
                .for_statement_init_expr_private_identifier(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn for_statement_init_expr_ts_as_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_ts_as_expression(
            span,
            (expression).raw,
            (type_annotation).raw,
        ))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_ts_satisfies_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_ts_satisfies_expression(
            span,
            (expression).raw,
            (type_annotation).raw,
        ))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_ts_type_assertion(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
        expression: Key<'id, Expr>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_ts_type_assertion(
            span,
            (type_annotation).raw,
            (expression).raw,
        ))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_ts_non_null_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(
            self.inner
                .for_statement_init_expr_ts_non_null_expression(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn for_statement_init_expr_ts_instantiation_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_arguments: Key<'id, TsTypeParameterInstantiation>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(
            self.inner
                .for_statement_init_expr_ts_instantiation_expression(
                    span,
                    (expression).raw,
                    (type_arguments).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn for_statement_init_expr_jsx_element(
        &mut self,
        span: Span,
        opening_element: Key<'id, JsxOpeningElement>,
        children: Key<'id, SubRange<JsxChild>>,
        closing_element: Option<Key<'id, JsxClosingElement>>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_jsx_element(
            span,
            (opening_element).raw,
            (children).raw,
            (closing_element).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn for_statement_init_expr_jsx_fragment(
        &mut self,
        span: Span,
        opening_fragment: Key<'id, JsxOpeningFragment>,
        children: Key<'id, SubRange<JsxChild>>,
        closing_fragment: Key<'id, JsxClosingFragment>,
    ) -> Key<'id, ForStatementInit> {
        Key::new(self.inner.for_statement_init_expr_jsx_fragment(
            span,
            (opening_fragment).raw,
            (children).raw,
            (closing_fragment).raw,
        ))
    }
    #[inline(always)]
    pub fn for_statement_left_variable_declaration(
        &mut self,
        span: Span,
        kind: VariableKind,
        declarators: Key<'id, SubRange<VariableDeclarator>>,
        declare: bool,
    ) -> Key<'id, ForStatementLeft> {
        Key::new(self.inner.for_statement_left_variable_declaration(
            span,
            kind,
            (declarators).raw,
            declare,
        ))
    }
    #[inline(always)]
    pub fn for_statement_left_assignment_target_simple_assignment_target_identifier_reference(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, ForStatementLeft> {
        Key::new(
            self.inner
                .for_statement_left_assignment_target_simple_assignment_target_identifier_reference(
                    span,
                    (name).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn for_statement_left_assignment_target_simple_assignment_target_member_expression(
        &mut self,
        span: Span,
        object: Key<'id, Expr>,
        property: Key<'id, PropertyKey>,
        computed: bool,
        optional: bool,
    ) -> Key<'id, ForStatementLeft> {
        Key::new(
            self.inner
                .for_statement_left_assignment_target_simple_assignment_target_member_expression(
                    span,
                    (object).raw,
                    (property).raw,
                    computed,
                    optional,
                ),
        )
    }
    #[inline(always)]
    pub fn for_statement_left_assignment_target_simple_assignment_target_ts_as_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, ForStatementLeft> {
        Key::new(
            self.inner
                .for_statement_left_assignment_target_simple_assignment_target_ts_as_expression(
                    span,
                    (expression).raw,
                    (type_annotation).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn for_statement_left_assignment_target_simple_assignment_target_ts_satisfies_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, ForStatementLeft> {
        Key::new(
            self
                .inner
                .for_statement_left_assignment_target_simple_assignment_target_ts_satisfies_expression(
                    span,
                    (expression).raw,
                    (type_annotation).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn for_statement_left_assignment_target_simple_assignment_target_ts_type_assertion(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
        expression: Key<'id, Expr>,
    ) -> Key<'id, ForStatementLeft> {
        Key::new(
            self.inner
                .for_statement_left_assignment_target_simple_assignment_target_ts_type_assertion(
                    span,
                    (type_annotation).raw,
                    (expression).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn for_statement_left_assignment_target_simple_assignment_target_ts_non_null_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, ForStatementLeft> {
        Key::new(
            self
                .inner
                .for_statement_left_assignment_target_simple_assignment_target_ts_non_null_expression(
                    span,
                    (expression).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn for_statement_left_assignment_target_array_pattern(
        &mut self,
        span: Span,
        elements: Key<'id, SubRange<Option<BindingPattern>>>,
        rest: Option<Key<'id, BindingRestElement>>,
    ) -> Key<'id, ForStatementLeft> {
        Key::new(
            self.inner
                .for_statement_left_assignment_target_array_pattern(
                    span,
                    (elements).raw,
                    (rest).map(Key::into_raw),
                ),
        )
    }
    #[inline(always)]
    pub fn for_statement_left_assignment_target_object_pattern(
        &mut self,
        span: Span,
        properties: Key<'id, SubRange<BindingProperty>>,
        rest: Option<Key<'id, BindingRestElement>>,
    ) -> Key<'id, ForStatementLeft> {
        Key::new(
            self.inner
                .for_statement_left_assignment_target_object_pattern(
                    span,
                    (properties).raw,
                    (rest).map(Key::into_raw),
                ),
        )
    }
    #[inline(always)]
    pub fn arrow_function_body_function_body(
        &mut self,
        span: Span,
        directives: Key<'id, SubRange<Directive>>,
        body: Key<'id, SubRange<Stmt>>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(
            self.inner
                .arrow_function_body_function_body(span, (directives).raw, (body).raw),
        )
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_identifier_reference(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(
            self.inner
                .arrow_function_body_expr_identifier_reference(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_this_expression(
        &mut self,
        span: Span,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_this_expression(span))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_super(&mut self, span: Span) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_super(span))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_meta_property(
        &mut self,
        span: Span,
        meta: Key<'id, IdentifierName>,
        property: Key<'id, IdentifierName>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_meta_property(
            span,
            (meta).raw,
            (property).raw,
        ))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_string_literal(
        &mut self,
        span: Span,
        value: Key<'id, AstWtf8>,
        raw: Key<'id, AstUtf8>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(
            self.inner
                .arrow_function_body_expr_string_literal(span, (value).raw, (raw).raw),
        )
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_numeric_literal(
        &mut self,
        span: Span,
        value: f64,
        raw: Option<Key<'id, AstUtf8>>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_numeric_literal(
            span,
            value,
            (raw).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_big_int_literal(
        &mut self,
        span: Span,
        raw: Key<'id, AstUtf8>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(
            self.inner
                .arrow_function_body_expr_big_int_literal(span, (raw).raw),
        )
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_boolean_literal(
        &mut self,
        span: Span,
        value: bool,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(
            self.inner
                .arrow_function_body_expr_boolean_literal(span, value),
        )
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_null_literal(
        &mut self,
        span: Span,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_null_literal(span))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_reg_exp_literal(
        &mut self,
        span: Span,
        pattern: Key<'id, AstUtf8>,
        flags: Key<'id, AstUtf8>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_reg_exp_literal(
            span,
            (pattern).raw,
            (flags).raw,
        ))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_template_literal(
        &mut self,
        span: Span,
        quasis: Key<'id, SubRange<TemplateElement>>,
        expressions: Key<'id, SubRange<Expr>>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_template_literal(
            span,
            (quasis).raw,
            (expressions).raw,
        ))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_binary_expression(
        &mut self,
        span: Span,
        left: Key<'id, Expr>,
        right: Key<'id, Expr>,
        operator: BinaryOperator,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_binary_expression(
            span,
            (left).raw,
            (right).raw,
            operator,
        ))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_logical_expression(
        &mut self,
        span: Span,
        left: Key<'id, Expr>,
        right: Key<'id, Expr>,
        operator: LogicalOperator,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_logical_expression(
            span,
            (left).raw,
            (right).raw,
            operator,
        ))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_unary_expression(
        &mut self,
        span: Span,
        argument: Key<'id, Expr>,
        operator: UnaryOperator,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_unary_expression(
            span,
            (argument).raw,
            operator,
        ))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_update_expression(
        &mut self,
        span: Span,
        argument: Key<'id, SimpleAssignmentTarget>,
        operator: UpdateOperator,
        prefix: bool,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_update_expression(
            span,
            (argument).raw,
            operator,
            prefix,
        ))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_assignment_expression(
        &mut self,
        span: Span,
        left: Key<'id, AssignmentTarget>,
        right: Key<'id, Expr>,
        operator: AssignmentOperator,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_assignment_expression(
            span,
            (left).raw,
            (right).raw,
            operator,
        ))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_conditional_expression(
        &mut self,
        span: Span,
        test: Key<'id, Expr>,
        consequent: Key<'id, Expr>,
        alternate: Key<'id, Expr>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_conditional_expression(
            span,
            (test).raw,
            (consequent).raw,
            (alternate).raw,
        ))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_sequence_expression(
        &mut self,
        span: Span,
        expressions: Key<'id, SubRange<Expr>>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(
            self.inner
                .arrow_function_body_expr_sequence_expression(span, (expressions).raw),
        )
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_member_expression(
        &mut self,
        span: Span,
        object: Key<'id, Expr>,
        property: Key<'id, PropertyKey>,
        computed: bool,
        optional: bool,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_member_expression(
            span,
            (object).raw,
            (property).raw,
            computed,
            optional,
        ))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_call_expression(
        &mut self,
        span: Span,
        callee: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        arguments: Key<'id, SubRange<Argument>>,
        optional: bool,
        pure: bool,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_call_expression(
            span,
            (callee).raw,
            (type_arguments).map(Key::into_raw),
            (arguments).raw,
            optional,
            pure,
        ))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_chain_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(
            self.inner
                .arrow_function_body_expr_chain_expression(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_new_expression(
        &mut self,
        span: Span,
        callee: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        arguments: Key<'id, SubRange<Argument>>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_new_expression(
            span,
            (callee).raw,
            (type_arguments).map(Key::into_raw),
            (arguments).raw,
        ))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_tagged_template_expression(
        &mut self,
        span: Span,
        tag: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        quasi: Key<'id, TemplateLiteral>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(
            self.inner
                .arrow_function_body_expr_tagged_template_expression(
                    span,
                    (tag).raw,
                    (type_arguments).map(Key::into_raw),
                    (quasi).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_arrow_function_expression(
        &mut self,
        span: Span,
        expression: bool,
        r#async: bool,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        body: Key<'id, ArrowFunctionBody>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(
            self.inner
                .arrow_function_body_expr_arrow_function_expression(
                    span,
                    expression,
                    r#async,
                    (type_parameters).map(Key::into_raw),
                    (params).raw,
                    (return_type).map(Key::into_raw),
                    (body).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_array_expression(
        &mut self,
        span: Span,
        elements: Key<'id, SubRange<Option<Argument>>>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(
            self.inner
                .arrow_function_body_expr_array_expression(span, (elements).raw),
        )
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_object_expression(
        &mut self,
        span: Span,
        properties: Key<'id, SubRange<ObjectPropertyKind>>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(
            self.inner
                .arrow_function_body_expr_object_expression(span, (properties).raw),
        )
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_parenthesized_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(
            self.inner
                .arrow_function_body_expr_parenthesized_expression(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_function(
        &mut self,
        span: Span,
        function_type: FunctionType,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        this_param: Option<Key<'id, TsThisParameter>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        body: Key<'id, FunctionBody>,
        generator: bool,
        r#async: bool,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_function(
            span,
            function_type,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (this_param).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
            (body).raw,
            generator,
            r#async,
        ))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_class(
        &mut self,
        span: Span,
        class_type: ClassType,
        decorators: Key<'id, SubRange<Decorator>>,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        super_class: Option<Key<'id, Expr>>,
        super_type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        implements: Key<'id, SubRange<TsClassImplements>>,
        body: Key<'id, ClassBody>,
        r#abstract: bool,
        declare: bool,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_class(
            span,
            class_type,
            (decorators).raw,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (super_class).map(Key::into_raw),
            (super_type_arguments).map(Key::into_raw),
            (implements).raw,
            (body).raw,
            r#abstract,
            declare,
        ))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_import_expression(
        &mut self,
        span: Span,
        source: Key<'id, Expr>,
        options: Option<Key<'id, Expr>>,
        phase: Option<ImportPhase>,
        sync: bool,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_import_expression(
            span,
            (source).raw,
            (options).map(Key::into_raw),
            phase,
            sync,
        ))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_await_expression(
        &mut self,
        span: Span,
        argument: Key<'id, Expr>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(
            self.inner
                .arrow_function_body_expr_await_expression(span, (argument).raw),
        )
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_yield_expression(
        &mut self,
        span: Span,
        argument: Option<Key<'id, Expr>>,
        delegate: bool,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_yield_expression(
            span,
            (argument).map(Key::into_raw),
            delegate,
        ))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_private_identifier(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(
            self.inner
                .arrow_function_body_expr_private_identifier(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_ts_as_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_ts_as_expression(
            span,
            (expression).raw,
            (type_annotation).raw,
        ))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_ts_satisfies_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_ts_satisfies_expression(
            span,
            (expression).raw,
            (type_annotation).raw,
        ))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_ts_type_assertion(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
        expression: Key<'id, Expr>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_ts_type_assertion(
            span,
            (type_annotation).raw,
            (expression).raw,
        ))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_ts_non_null_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(
            self.inner
                .arrow_function_body_expr_ts_non_null_expression(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_ts_instantiation_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_arguments: Key<'id, TsTypeParameterInstantiation>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(
            self.inner
                .arrow_function_body_expr_ts_instantiation_expression(
                    span,
                    (expression).raw,
                    (type_arguments).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_jsx_element(
        &mut self,
        span: Span,
        opening_element: Key<'id, JsxOpeningElement>,
        children: Key<'id, SubRange<JsxChild>>,
        closing_element: Option<Key<'id, JsxClosingElement>>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_jsx_element(
            span,
            (opening_element).raw,
            (children).raw,
            (closing_element).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn arrow_function_body_expr_jsx_fragment(
        &mut self,
        span: Span,
        opening_fragment: Key<'id, JsxOpeningFragment>,
        children: Key<'id, SubRange<JsxChild>>,
        closing_fragment: Key<'id, JsxClosingFragment>,
    ) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.inner.arrow_function_body_expr_jsx_fragment(
            span,
            (opening_fragment).raw,
            (children).raw,
            (closing_fragment).raw,
        ))
    }
    #[inline(always)]
    pub fn formal_parameter_item_formal_parameter(
        &mut self,
        span: Span,
        decorators: Key<'id, SubRange<Decorator>>,
        pattern: Key<'id, FormalParameterPattern>,
        type_annotation: Option<Key<'id, TsTypeAnnotation>>,
        initializer: Option<Key<'id, Expr>>,
        optional: bool,
    ) -> Key<'id, FormalParameterItem> {
        Key::new(self.inner.formal_parameter_item_formal_parameter(
            span,
            (decorators).raw,
            (pattern).raw,
            (type_annotation).map(Key::into_raw),
            (initializer).map(Key::into_raw),
            optional,
        ))
    }
    #[inline(always)]
    pub fn formal_parameter_item_ts_parameter_property(
        &mut self,
        span: Span,
        decorators: Key<'id, SubRange<Decorator>>,
        parameter: Key<'id, FormalParameter>,
        r#override: bool,
        readonly: bool,
        accessibility: Accessibility,
    ) -> Key<'id, FormalParameterItem> {
        Key::new(self.inner.formal_parameter_item_ts_parameter_property(
            span,
            (decorators).raw,
            (parameter).raw,
            r#override,
            readonly,
            accessibility,
        ))
    }
    #[inline(always)]
    pub fn formal_parameter_pattern_binding_identifier(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, FormalParameterPattern> {
        Key::new(
            self.inner
                .formal_parameter_pattern_binding_identifier(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn formal_parameter_pattern_array_pattern(
        &mut self,
        span: Span,
        elements: Key<'id, SubRange<Option<BindingPattern>>>,
        rest: Option<Key<'id, BindingRestElement>>,
    ) -> Key<'id, FormalParameterPattern> {
        Key::new(self.inner.formal_parameter_pattern_array_pattern(
            span,
            (elements).raw,
            (rest).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn formal_parameter_pattern_object_pattern(
        &mut self,
        span: Span,
        properties: Key<'id, SubRange<BindingProperty>>,
        rest: Option<Key<'id, BindingRestElement>>,
    ) -> Key<'id, FormalParameterPattern> {
        Key::new(self.inner.formal_parameter_pattern_object_pattern(
            span,
            (properties).raw,
            (rest).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn class_element_method_definition(
        &mut self,
        span: Span,
        decorators: Key<'id, SubRange<Decorator>>,
        key: Key<'id, PropertyKey>,
        value: Key<'id, Function>,
        kind: MethodDefinitionKind,
        computed: bool,
        r#static: bool,
        r#override: bool,
        optional: bool,
        r#abstract: bool,
        accessibility: Accessibility,
    ) -> Key<'id, ClassElement> {
        Key::new(self.inner.class_element_method_definition(
            span,
            (decorators).raw,
            (key).raw,
            (value).raw,
            kind,
            computed,
            r#static,
            r#override,
            optional,
            r#abstract,
            accessibility,
        ))
    }
    #[inline(always)]
    pub fn class_element_property_definition(
        &mut self,
        span: Span,
        decorators: Key<'id, SubRange<Decorator>>,
        key: Key<'id, PropertyKey>,
        type_annotation: Option<Key<'id, TsTypeAnnotation>>,
        value: Option<Key<'id, Expr>>,
        computed: bool,
        r#static: bool,
        accessor: bool,
        declare: bool,
        r#override: bool,
        optional: bool,
        definite: bool,
        readonly: bool,
        r#abstract: bool,
        accessibility: Accessibility,
    ) -> Key<'id, ClassElement> {
        Key::new(self.inner.class_element_property_definition(
            span,
            (decorators).raw,
            (key).raw,
            (type_annotation).map(Key::into_raw),
            (value).map(Key::into_raw),
            computed,
            r#static,
            accessor,
            declare,
            r#override,
            optional,
            definite,
            readonly,
            r#abstract,
            accessibility,
        ))
    }
    #[inline(always)]
    pub fn class_element_static_block(
        &mut self,
        span: Span,
        body: Key<'id, SubRange<Stmt>>,
    ) -> Key<'id, ClassElement> {
        Key::new(self.inner.class_element_static_block(span, (body).raw))
    }
    #[inline(always)]
    pub fn class_element_ts_method_definition(
        &mut self,
        span: Span,
        decorators: Key<'id, SubRange<Decorator>>,
        key: Key<'id, PropertyKey>,
        value: Key<'id, TsFunction>,
        kind: MethodDefinitionKind,
        computed: bool,
        r#static: bool,
        r#override: bool,
        optional: bool,
        r#abstract: bool,
        accessibility: Accessibility,
    ) -> Key<'id, ClassElement> {
        Key::new(self.inner.class_element_ts_method_definition(
            span,
            (decorators).raw,
            (key).raw,
            (value).raw,
            kind,
            computed,
            r#static,
            r#override,
            optional,
            r#abstract,
            accessibility,
        ))
    }
    #[inline(always)]
    pub fn class_element_ts_index_signature(
        &mut self,
        span: Span,
        parameters: Key<'id, SubRange<TsIndexSignatureParameter>>,
        type_annotation: Key<'id, TsTypeAnnotation>,
        readonly: bool,
        r#static: bool,
    ) -> Key<'id, ClassElement> {
        Key::new(self.inner.class_element_ts_index_signature(
            span,
            (parameters).raw,
            (type_annotation).raw,
            readonly,
            r#static,
        ))
    }
    #[inline(always)]
    pub fn import_declaration_specifier_import_specifier(
        &mut self,
        span: Span,
        imported: Key<'id, ModuleExportName>,
        local: Key<'id, BindingIdentifier>,
        import_kind: ImportOrExportKind,
    ) -> Key<'id, ImportDeclarationSpecifier> {
        Key::new(self.inner.import_declaration_specifier_import_specifier(
            span,
            (imported).raw,
            (local).raw,
            import_kind,
        ))
    }
    #[inline(always)]
    pub fn import_declaration_specifier_import_default_specifier(
        &mut self,
        span: Span,
        local: Key<'id, BindingIdentifier>,
    ) -> Key<'id, ImportDeclarationSpecifier> {
        Key::new(
            self.inner
                .import_declaration_specifier_import_default_specifier(span, (local).raw),
        )
    }
    #[inline(always)]
    pub fn import_declaration_specifier_import_namespace_specifier(
        &mut self,
        span: Span,
        local: Key<'id, BindingIdentifier>,
    ) -> Key<'id, ImportDeclarationSpecifier> {
        Key::new(
            self.inner
                .import_declaration_specifier_import_namespace_specifier(span, (local).raw),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_identifier_reference(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_identifier_reference(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_this_expression(
        &mut self,
        span: Span,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_this_expression(span),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_super(
        &mut self,
        span: Span,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(self.inner.export_default_declaration_kind_expr_super(span))
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_meta_property(
        &mut self,
        span: Span,
        meta: Key<'id, IdentifierName>,
        property: Key<'id, IdentifierName>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_meta_property(
                    span,
                    (meta).raw,
                    (property).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_string_literal(
        &mut self,
        span: Span,
        value: Key<'id, AstWtf8>,
        raw: Key<'id, AstUtf8>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_string_literal(span, (value).raw, (raw).raw),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_numeric_literal(
        &mut self,
        span: Span,
        value: f64,
        raw: Option<Key<'id, AstUtf8>>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_numeric_literal(
                    span,
                    value,
                    (raw).map(Key::into_raw),
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_big_int_literal(
        &mut self,
        span: Span,
        raw: Key<'id, AstUtf8>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_big_int_literal(span, (raw).raw),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_boolean_literal(
        &mut self,
        span: Span,
        value: bool,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_boolean_literal(span, value),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_null_literal(
        &mut self,
        span: Span,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_null_literal(span),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_reg_exp_literal(
        &mut self,
        span: Span,
        pattern: Key<'id, AstUtf8>,
        flags: Key<'id, AstUtf8>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_reg_exp_literal(
                    span,
                    (pattern).raw,
                    (flags).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_template_literal(
        &mut self,
        span: Span,
        quasis: Key<'id, SubRange<TemplateElement>>,
        expressions: Key<'id, SubRange<Expr>>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_template_literal(
                    span,
                    (quasis).raw,
                    (expressions).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_binary_expression(
        &mut self,
        span: Span,
        left: Key<'id, Expr>,
        right: Key<'id, Expr>,
        operator: BinaryOperator,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_binary_expression(
                    span,
                    (left).raw,
                    (right).raw,
                    operator,
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_logical_expression(
        &mut self,
        span: Span,
        left: Key<'id, Expr>,
        right: Key<'id, Expr>,
        operator: LogicalOperator,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_logical_expression(
                    span,
                    (left).raw,
                    (right).raw,
                    operator,
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_unary_expression(
        &mut self,
        span: Span,
        argument: Key<'id, Expr>,
        operator: UnaryOperator,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_unary_expression(
                    span,
                    (argument).raw,
                    operator,
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_update_expression(
        &mut self,
        span: Span,
        argument: Key<'id, SimpleAssignmentTarget>,
        operator: UpdateOperator,
        prefix: bool,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_update_expression(
                    span,
                    (argument).raw,
                    operator,
                    prefix,
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_assignment_expression(
        &mut self,
        span: Span,
        left: Key<'id, AssignmentTarget>,
        right: Key<'id, Expr>,
        operator: AssignmentOperator,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_assignment_expression(
                    span,
                    (left).raw,
                    (right).raw,
                    operator,
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_conditional_expression(
        &mut self,
        span: Span,
        test: Key<'id, Expr>,
        consequent: Key<'id, Expr>,
        alternate: Key<'id, Expr>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_conditional_expression(
                    span,
                    (test).raw,
                    (consequent).raw,
                    (alternate).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_sequence_expression(
        &mut self,
        span: Span,
        expressions: Key<'id, SubRange<Expr>>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_sequence_expression(span, (expressions).raw),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_member_expression(
        &mut self,
        span: Span,
        object: Key<'id, Expr>,
        property: Key<'id, PropertyKey>,
        computed: bool,
        optional: bool,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_member_expression(
                    span,
                    (object).raw,
                    (property).raw,
                    computed,
                    optional,
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_call_expression(
        &mut self,
        span: Span,
        callee: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        arguments: Key<'id, SubRange<Argument>>,
        optional: bool,
        pure: bool,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_call_expression(
                    span,
                    (callee).raw,
                    (type_arguments).map(Key::into_raw),
                    (arguments).raw,
                    optional,
                    pure,
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_chain_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_chain_expression(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_new_expression(
        &mut self,
        span: Span,
        callee: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        arguments: Key<'id, SubRange<Argument>>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_new_expression(
                    span,
                    (callee).raw,
                    (type_arguments).map(Key::into_raw),
                    (arguments).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_tagged_template_expression(
        &mut self,
        span: Span,
        tag: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        quasi: Key<'id, TemplateLiteral>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_tagged_template_expression(
                    span,
                    (tag).raw,
                    (type_arguments).map(Key::into_raw),
                    (quasi).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_arrow_function_expression(
        &mut self,
        span: Span,
        expression: bool,
        r#async: bool,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        body: Key<'id, ArrowFunctionBody>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_arrow_function_expression(
                    span,
                    expression,
                    r#async,
                    (type_parameters).map(Key::into_raw),
                    (params).raw,
                    (return_type).map(Key::into_raw),
                    (body).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_array_expression(
        &mut self,
        span: Span,
        elements: Key<'id, SubRange<Option<Argument>>>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_array_expression(span, (elements).raw),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_object_expression(
        &mut self,
        span: Span,
        properties: Key<'id, SubRange<ObjectPropertyKind>>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_object_expression(span, (properties).raw),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_parenthesized_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_parenthesized_expression(
                    span,
                    (expression).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_function(
        &mut self,
        span: Span,
        function_type: FunctionType,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        this_param: Option<Key<'id, TsThisParameter>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        body: Key<'id, FunctionBody>,
        generator: bool,
        r#async: bool,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(self.inner.export_default_declaration_kind_expr_function(
            span,
            function_type,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (this_param).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
            (body).raw,
            generator,
            r#async,
        ))
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_class(
        &mut self,
        span: Span,
        class_type: ClassType,
        decorators: Key<'id, SubRange<Decorator>>,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        super_class: Option<Key<'id, Expr>>,
        super_type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        implements: Key<'id, SubRange<TsClassImplements>>,
        body: Key<'id, ClassBody>,
        r#abstract: bool,
        declare: bool,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(self.inner.export_default_declaration_kind_expr_class(
            span,
            class_type,
            (decorators).raw,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (super_class).map(Key::into_raw),
            (super_type_arguments).map(Key::into_raw),
            (implements).raw,
            (body).raw,
            r#abstract,
            declare,
        ))
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_import_expression(
        &mut self,
        span: Span,
        source: Key<'id, Expr>,
        options: Option<Key<'id, Expr>>,
        phase: Option<ImportPhase>,
        sync: bool,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_import_expression(
                    span,
                    (source).raw,
                    (options).map(Key::into_raw),
                    phase,
                    sync,
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_await_expression(
        &mut self,
        span: Span,
        argument: Key<'id, Expr>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_await_expression(span, (argument).raw),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_yield_expression(
        &mut self,
        span: Span,
        argument: Option<Key<'id, Expr>>,
        delegate: bool,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_yield_expression(
                    span,
                    (argument).map(Key::into_raw),
                    delegate,
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_private_identifier(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_private_identifier(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_ts_as_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_ts_as_expression(
                    span,
                    (expression).raw,
                    (type_annotation).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_ts_satisfies_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_ts_satisfies_expression(
                    span,
                    (expression).raw,
                    (type_annotation).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_ts_type_assertion(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
        expression: Key<'id, Expr>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_ts_type_assertion(
                    span,
                    (type_annotation).raw,
                    (expression).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_ts_non_null_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_ts_non_null_expression(
                    span,
                    (expression).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_ts_instantiation_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_arguments: Key<'id, TsTypeParameterInstantiation>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_ts_instantiation_expression(
                    span,
                    (expression).raw,
                    (type_arguments).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_jsx_element(
        &mut self,
        span: Span,
        opening_element: Key<'id, JsxOpeningElement>,
        children: Key<'id, SubRange<JsxChild>>,
        closing_element: Option<Key<'id, JsxClosingElement>>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(self.inner.export_default_declaration_kind_expr_jsx_element(
            span,
            (opening_element).raw,
            (children).raw,
            (closing_element).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_expr_jsx_fragment(
        &mut self,
        span: Span,
        opening_fragment: Key<'id, JsxOpeningFragment>,
        children: Key<'id, SubRange<JsxChild>>,
        closing_fragment: Key<'id, JsxClosingFragment>,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_expr_jsx_fragment(
                    span,
                    (opening_fragment).raw,
                    (children).raw,
                    (closing_fragment).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_function(
        &mut self,
        span: Span,
        function_type: FunctionType,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        this_param: Option<Key<'id, TsThisParameter>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        body: Key<'id, FunctionBody>,
        generator: bool,
        r#async: bool,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(self.inner.export_default_declaration_kind_function(
            span,
            function_type,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (this_param).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
            (body).raw,
            generator,
            r#async,
        ))
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_class(
        &mut self,
        span: Span,
        class_type: ClassType,
        decorators: Key<'id, SubRange<Decorator>>,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        super_class: Option<Key<'id, Expr>>,
        super_type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        implements: Key<'id, SubRange<TsClassImplements>>,
        body: Key<'id, ClassBody>,
        r#abstract: bool,
        declare: bool,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(self.inner.export_default_declaration_kind_class(
            span,
            class_type,
            (decorators).raw,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (super_class).map(Key::into_raw),
            (super_type_arguments).map(Key::into_raw),
            (implements).raw,
            (body).raw,
            r#abstract,
            declare,
        ))
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_ts_function(
        &mut self,
        span: Span,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        this_param: Option<Key<'id, TsThisParameter>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        generator: bool,
        r#async: bool,
        declare: bool,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(self.inner.export_default_declaration_kind_ts_function(
            span,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (this_param).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
            generator,
            r#async,
            declare,
        ))
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_ts_interface_declaration(
        &mut self,
        span: Span,
        id: Key<'id, BindingIdentifier>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        extends: Key<'id, SubRange<TsInterfaceHeritage>>,
        body: Key<'id, TsInterfaceBody>,
        declare: bool,
    ) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(
            self.inner
                .export_default_declaration_kind_ts_interface_declaration(
                    span,
                    (id).raw,
                    (type_parameters).map(Key::into_raw),
                    (extends).raw,
                    (body).raw,
                    declare,
                ),
        )
    }
    #[inline(always)]
    pub fn super_(&mut self, span: Span) -> Key<'id, Super> {
        Key::new(self.inner.super_(span))
    }
    #[inline(always)]
    pub fn this_expression(&mut self, span: Span) -> Key<'id, ThisExpression> {
        Key::new(self.inner.this_expression(span))
    }
    #[inline(always)]
    pub fn string_literal(
        &mut self,
        span: Span,
        value: Key<'id, AstWtf8>,
        raw: Key<'id, AstUtf8>,
    ) -> Key<'id, StringLiteral> {
        Key::new(self.inner.string_literal(span, (value).raw, (raw).raw))
    }
    #[inline(always)]
    pub fn numeric_literal(
        &mut self,
        span: Span,
        value: f64,
        raw: Option<Key<'id, AstUtf8>>,
    ) -> Key<'id, NumericLiteral> {
        Key::new(
            self.inner
                .numeric_literal(span, value, (raw).map(Key::into_raw)),
        )
    }
    #[inline(always)]
    pub fn big_int_literal(
        &mut self,
        span: Span,
        raw: Key<'id, AstUtf8>,
    ) -> Key<'id, BigIntLiteral> {
        Key::new(self.inner.big_int_literal(span, (raw).raw))
    }
    #[inline(always)]
    pub fn boolean_literal(&mut self, span: Span, value: bool) -> Key<'id, BooleanLiteral> {
        Key::new(self.inner.boolean_literal(span, value))
    }
    #[inline(always)]
    pub fn null_literal(&mut self, span: Span) -> Key<'id, NullLiteral> {
        Key::new(self.inner.null_literal(span))
    }
    #[inline(always)]
    pub fn reg_exp_literal(
        &mut self,
        span: Span,
        pattern: Key<'id, AstUtf8>,
        flags: Key<'id, AstUtf8>,
    ) -> Key<'id, RegExpLiteral> {
        Key::new(self.inner.reg_exp_literal(span, (pattern).raw, (flags).raw))
    }
    #[inline(always)]
    pub fn template_literal(
        &mut self,
        span: Span,
        quasis: Key<'id, SubRange<TemplateElement>>,
        expressions: Key<'id, SubRange<Expr>>,
    ) -> Key<'id, TemplateLiteral> {
        Key::new(
            self.inner
                .template_literal(span, (quasis).raw, (expressions).raw),
        )
    }
    #[inline(always)]
    pub fn template_element(
        &mut self,
        span: Span,
        cooked: Key<'id, AstWtf8>,
        raw: Key<'id, AstUtf8>,
        tail: bool,
        is_cooked_undefined: bool,
    ) -> Key<'id, TemplateElement> {
        Key::new(self.inner.template_element(
            span,
            (cooked).raw,
            (raw).raw,
            tail,
            is_cooked_undefined,
        ))
    }
    #[inline(always)]
    pub fn identifier_reference(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, IdentifierReference> {
        Key::new(self.inner.identifier_reference(span, (name).raw))
    }
    #[inline(always)]
    pub fn private_identifier(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, PrivateIdentifier> {
        Key::new(self.inner.private_identifier(span, (name).raw))
    }
    #[inline(always)]
    pub fn binding_identifier(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, BindingIdentifier> {
        Key::new(self.inner.binding_identifier(span, (name).raw))
    }
    #[inline(always)]
    pub fn identifier_name(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, IdentifierName> {
        Key::new(self.inner.identifier_name(span, (name).raw))
    }
    #[inline(always)]
    pub fn label_identifier(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, LabelIdentifier> {
        Key::new(self.inner.label_identifier(span, (name).raw))
    }
    #[inline(always)]
    pub fn assignment_pattern(
        &mut self,
        span: Span,
        left: Key<'id, BindingPattern>,
        right: Key<'id, Expr>,
    ) -> Key<'id, AssignmentPattern> {
        Key::new(self.inner.assignment_pattern(span, (left).raw, (right).raw))
    }
    #[inline(always)]
    pub fn binding_rest_element(
        &mut self,
        span: Span,
        argument: Key<'id, BindingPattern>,
    ) -> Key<'id, BindingRestElement> {
        Key::new(self.inner.binding_rest_element(span, (argument).raw))
    }
    #[inline(always)]
    pub fn array_pattern(
        &mut self,
        span: Span,
        elements: Key<'id, SubRange<Option<BindingPattern>>>,
        rest: Option<Key<'id, BindingRestElement>>,
    ) -> Key<'id, ArrayPattern> {
        Key::new(
            self.inner
                .array_pattern(span, (elements).raw, (rest).map(Key::into_raw)),
        )
    }
    #[inline(always)]
    pub fn object_pattern(
        &mut self,
        span: Span,
        properties: Key<'id, SubRange<BindingProperty>>,
        rest: Option<Key<'id, BindingRestElement>>,
    ) -> Key<'id, ObjectPattern> {
        Key::new(
            self.inner
                .object_pattern(span, (properties).raw, (rest).map(Key::into_raw)),
        )
    }
    #[inline(always)]
    pub fn binding_property(
        &mut self,
        span: Span,
        key: Key<'id, PropertyKey>,
        value: Key<'id, BindingPattern>,
        shorthand: bool,
        computed: bool,
    ) -> Key<'id, BindingProperty> {
        Key::new(
            self.inner
                .binding_property(span, (key).raw, (value).raw, shorthand, computed),
        )
    }
    #[inline(always)]
    pub fn binary_expression(
        &mut self,
        span: Span,
        left: Key<'id, Expr>,
        right: Key<'id, Expr>,
        operator: BinaryOperator,
    ) -> Key<'id, BinaryExpression> {
        Key::new(
            self.inner
                .binary_expression(span, (left).raw, (right).raw, operator),
        )
    }
    #[inline(always)]
    pub fn logical_expression(
        &mut self,
        span: Span,
        left: Key<'id, Expr>,
        right: Key<'id, Expr>,
        operator: LogicalOperator,
    ) -> Key<'id, LogicalExpression> {
        Key::new(
            self.inner
                .logical_expression(span, (left).raw, (right).raw, operator),
        )
    }
    #[inline(always)]
    pub fn conditional_expression(
        &mut self,
        span: Span,
        test: Key<'id, Expr>,
        consequent: Key<'id, Expr>,
        alternate: Key<'id, Expr>,
    ) -> Key<'id, ConditionalExpression> {
        Key::new(self.inner.conditional_expression(
            span,
            (test).raw,
            (consequent).raw,
            (alternate).raw,
        ))
    }
    #[inline(always)]
    pub fn unary_expression(
        &mut self,
        span: Span,
        argument: Key<'id, Expr>,
        operator: UnaryOperator,
    ) -> Key<'id, UnaryExpression> {
        Key::new(self.inner.unary_expression(span, (argument).raw, operator))
    }
    #[inline(always)]
    pub fn update_expression(
        &mut self,
        span: Span,
        argument: Key<'id, SimpleAssignmentTarget>,
        operator: UpdateOperator,
        prefix: bool,
    ) -> Key<'id, UpdateExpression> {
        Key::new(
            self.inner
                .update_expression(span, (argument).raw, operator, prefix),
        )
    }
    #[inline(always)]
    pub fn assignment_expression(
        &mut self,
        span: Span,
        left: Key<'id, AssignmentTarget>,
        right: Key<'id, Expr>,
        operator: AssignmentOperator,
    ) -> Key<'id, AssignmentExpression> {
        Key::new(
            self.inner
                .assignment_expression(span, (left).raw, (right).raw, operator),
        )
    }
    #[inline(always)]
    pub fn variable_declaration(
        &mut self,
        span: Span,
        kind: VariableKind,
        declarators: Key<'id, SubRange<VariableDeclarator>>,
        declare: bool,
    ) -> Key<'id, VariableDeclaration> {
        Key::new(
            self.inner
                .variable_declaration(span, kind, (declarators).raw, declare),
        )
    }
    #[inline(always)]
    pub fn variable_declarator(
        &mut self,
        span: Span,
        id: Key<'id, BindingPattern>,
        type_annotation: Option<Key<'id, TsTypeAnnotation>>,
        init: Option<Key<'id, Expr>>,
        definite: bool,
    ) -> Key<'id, VariableDeclarator> {
        Key::new(self.inner.variable_declarator(
            span,
            (id).raw,
            (type_annotation).map(Key::into_raw),
            (init).map(Key::into_raw),
            definite,
        ))
    }
    #[inline(always)]
    pub fn if_statement(
        &mut self,
        span: Span,
        test: Key<'id, Expr>,
        consequent: Key<'id, Stmt>,
        alternate: Option<Key<'id, Stmt>>,
    ) -> Key<'id, IfStatement> {
        Key::new(self.inner.if_statement(
            span,
            (test).raw,
            (consequent).raw,
            (alternate).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn switch_statement(
        &mut self,
        span: Span,
        discriminant: Key<'id, Expr>,
        cases: Key<'id, SubRange<SwitchCase>>,
    ) -> Key<'id, SwitchStatement> {
        Key::new(
            self.inner
                .switch_statement(span, (discriminant).raw, (cases).raw),
        )
    }
    #[inline(always)]
    pub fn switch_case(
        &mut self,
        span: Span,
        test: Option<Key<'id, Expr>>,
        consequent: Key<'id, SubRange<Stmt>>,
    ) -> Key<'id, SwitchCase> {
        Key::new(
            self.inner
                .switch_case(span, (test).map(Key::into_raw), (consequent).raw),
        )
    }
    #[inline(always)]
    pub fn for_statement(
        &mut self,
        span: Span,
        init: Option<Key<'id, ForStatementInit>>,
        test: Option<Key<'id, Expr>>,
        update: Option<Key<'id, Expr>>,
        body: Key<'id, Stmt>,
    ) -> Key<'id, ForStatement> {
        Key::new(self.inner.for_statement(
            span,
            (init).map(Key::into_raw),
            (test).map(Key::into_raw),
            (update).map(Key::into_raw),
            (body).raw,
        ))
    }
    #[inline(always)]
    pub fn for_in_statement(
        &mut self,
        span: Span,
        left: Key<'id, ForStatementLeft>,
        right: Key<'id, Expr>,
        body: Key<'id, Stmt>,
    ) -> Key<'id, ForInStatement> {
        Key::new(
            self.inner
                .for_in_statement(span, (left).raw, (right).raw, (body).raw),
        )
    }
    #[inline(always)]
    pub fn for_of_statement(
        &mut self,
        span: Span,
        left: Key<'id, ForStatementLeft>,
        right: Key<'id, Expr>,
        body: Key<'id, Stmt>,
        r#await: bool,
    ) -> Key<'id, ForOfStatement> {
        Key::new(
            self.inner
                .for_of_statement(span, (left).raw, (right).raw, (body).raw, r#await),
        )
    }
    #[inline(always)]
    pub fn try_statement(
        &mut self,
        span: Span,
        block: Key<'id, BlockStatement>,
        handler: Option<Key<'id, CatchClause>>,
        finalizer: Option<Key<'id, BlockStatement>>,
    ) -> Key<'id, TryStatement> {
        Key::new(self.inner.try_statement(
            span,
            (block).raw,
            (handler).map(Key::into_raw),
            (finalizer).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn catch_clause(
        &mut self,
        span: Span,
        param: Option<Key<'id, BindingPattern>>,
        type_annotation: Option<Key<'id, TsTypeAnnotation>>,
        body: Key<'id, BlockStatement>,
    ) -> Key<'id, CatchClause> {
        Key::new(self.inner.catch_clause(
            span,
            (param).map(Key::into_raw),
            (type_annotation).map(Key::into_raw),
            (body).raw,
        ))
    }
    #[inline(always)]
    pub fn break_statement(
        &mut self,
        span: Span,
        label: Option<Key<'id, LabelIdentifier>>,
    ) -> Key<'id, BreakStatement> {
        Key::new(self.inner.break_statement(span, (label).map(Key::into_raw)))
    }
    #[inline(always)]
    pub fn continue_statement(
        &mut self,
        span: Span,
        label: Option<Key<'id, LabelIdentifier>>,
    ) -> Key<'id, ContinueStatement> {
        Key::new(
            self.inner
                .continue_statement(span, (label).map(Key::into_raw)),
        )
    }
    #[inline(always)]
    pub fn labeled_statement(
        &mut self,
        span: Span,
        label: Key<'id, LabelIdentifier>,
        body: Key<'id, Stmt>,
    ) -> Key<'id, LabeledStatement> {
        Key::new(self.inner.labeled_statement(span, (label).raw, (body).raw))
    }
    #[inline(always)]
    pub fn expression_statement(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, ExpressionStatement> {
        Key::new(self.inner.expression_statement(span, (expression).raw))
    }
    #[inline(always)]
    pub fn return_statement(
        &mut self,
        span: Span,
        argument: Option<Key<'id, Expr>>,
    ) -> Key<'id, ReturnStatement> {
        Key::new(
            self.inner
                .return_statement(span, (argument).map(Key::into_raw)),
        )
    }
    #[inline(always)]
    pub fn throw_statement(
        &mut self,
        span: Span,
        argument: Key<'id, Expr>,
    ) -> Key<'id, ThrowStatement> {
        Key::new(self.inner.throw_statement(span, (argument).raw))
    }
    #[inline(always)]
    pub fn debugger_statement(&mut self, span: Span) -> Key<'id, DebuggerStatement> {
        Key::new(self.inner.debugger_statement(span))
    }
    #[inline(always)]
    pub fn empty_statement(&mut self, span: Span) -> Key<'id, EmptyStatement> {
        Key::new(self.inner.empty_statement(span))
    }
    #[inline(always)]
    pub fn directive(
        &mut self,
        span: Span,
        expression: Key<'id, StringLiteral>,
        value: Key<'id, AstUtf8>,
    ) -> Key<'id, Directive> {
        Key::new(self.inner.directive(span, (expression).raw, (value).raw))
    }
    #[inline(always)]
    pub fn decorator(&mut self, span: Span, expression: Key<'id, Expr>) -> Key<'id, Decorator> {
        Key::new(self.inner.decorator(span, (expression).raw))
    }
    #[inline(always)]
    pub fn class(
        &mut self,
        span: Span,
        class_type: ClassType,
        decorators: Key<'id, SubRange<Decorator>>,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        super_class: Option<Key<'id, Expr>>,
        super_type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        implements: Key<'id, SubRange<TsClassImplements>>,
        body: Key<'id, ClassBody>,
        r#abstract: bool,
        declare: bool,
    ) -> Key<'id, Class> {
        Key::new(self.inner.class(
            span,
            class_type,
            (decorators).raw,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (super_class).map(Key::into_raw),
            (super_type_arguments).map(Key::into_raw),
            (implements).raw,
            (body).raw,
            r#abstract,
            declare,
        ))
    }
    #[inline(always)]
    pub fn class_body(
        &mut self,
        span: Span,
        body: Key<'id, SubRange<ClassElement>>,
    ) -> Key<'id, ClassBody> {
        Key::new(self.inner.class_body(span, (body).raw))
    }
    #[inline(always)]
    pub fn method_definition(
        &mut self,
        span: Span,
        decorators: Key<'id, SubRange<Decorator>>,
        key: Key<'id, PropertyKey>,
        value: Key<'id, Function>,
        kind: MethodDefinitionKind,
        computed: bool,
        r#static: bool,
        r#override: bool,
        optional: bool,
        r#abstract: bool,
        accessibility: Accessibility,
    ) -> Key<'id, MethodDefinition> {
        Key::new(self.inner.method_definition(
            span,
            (decorators).raw,
            (key).raw,
            (value).raw,
            kind,
            computed,
            r#static,
            r#override,
            optional,
            r#abstract,
            accessibility,
        ))
    }
    #[inline(always)]
    pub fn property_definition(
        &mut self,
        span: Span,
        decorators: Key<'id, SubRange<Decorator>>,
        key: Key<'id, PropertyKey>,
        type_annotation: Option<Key<'id, TsTypeAnnotation>>,
        value: Option<Key<'id, Expr>>,
        computed: bool,
        r#static: bool,
        accessor: bool,
        declare: bool,
        r#override: bool,
        optional: bool,
        definite: bool,
        readonly: bool,
        r#abstract: bool,
        accessibility: Accessibility,
    ) -> Key<'id, PropertyDefinition> {
        Key::new(self.inner.property_definition(
            span,
            (decorators).raw,
            (key).raw,
            (type_annotation).map(Key::into_raw),
            (value).map(Key::into_raw),
            computed,
            r#static,
            accessor,
            declare,
            r#override,
            optional,
            definite,
            readonly,
            r#abstract,
            accessibility,
        ))
    }
    #[inline(always)]
    pub fn static_block(
        &mut self,
        span: Span,
        body: Key<'id, SubRange<Stmt>>,
    ) -> Key<'id, StaticBlock> {
        Key::new(self.inner.static_block(span, (body).raw))
    }
    #[inline(always)]
    pub fn function(
        &mut self,
        span: Span,
        function_type: FunctionType,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        this_param: Option<Key<'id, TsThisParameter>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        body: Key<'id, FunctionBody>,
        generator: bool,
        r#async: bool,
    ) -> Key<'id, Function> {
        Key::new(self.inner.function(
            span,
            function_type,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (this_param).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
            (body).raw,
            generator,
            r#async,
        ))
    }
    #[inline(always)]
    pub fn function_body(
        &mut self,
        span: Span,
        directives: Key<'id, SubRange<Directive>>,
        body: Key<'id, SubRange<Stmt>>,
    ) -> Key<'id, FunctionBody> {
        Key::new(self.inner.function_body(span, (directives).raw, (body).raw))
    }
    #[inline(always)]
    pub fn block_statement(
        &mut self,
        span: Span,
        body: Key<'id, SubRange<Stmt>>,
    ) -> Key<'id, BlockStatement> {
        Key::new(self.inner.block_statement(span, (body).raw))
    }
    #[inline(always)]
    pub fn while_statement(
        &mut self,
        span: Span,
        test: Key<'id, Expr>,
        body: Key<'id, Stmt>,
    ) -> Key<'id, WhileStatement> {
        Key::new(self.inner.while_statement(span, (test).raw, (body).raw))
    }
    #[inline(always)]
    pub fn do_while_statement(
        &mut self,
        span: Span,
        body: Key<'id, Stmt>,
        test: Key<'id, Expr>,
    ) -> Key<'id, DoWhileStatement> {
        Key::new(self.inner.do_while_statement(span, (body).raw, (test).raw))
    }
    #[inline(always)]
    pub fn with_statement(
        &mut self,
        span: Span,
        object: Key<'id, Expr>,
        body: Key<'id, Stmt>,
    ) -> Key<'id, WithStatement> {
        Key::new(self.inner.with_statement(span, (object).raw, (body).raw))
    }
    #[inline(always)]
    pub fn formal_parameters(
        &mut self,
        span: Span,
        items: Key<'id, SubRange<FormalParameterItem>>,
        rest: Option<Key<'id, FormalParameterRest>>,
        kind: FormalParameterKind,
    ) -> Key<'id, FormalParameters> {
        Key::new(
            self.inner
                .formal_parameters(span, (items).raw, (rest).map(Key::into_raw), kind),
        )
    }
    #[inline(always)]
    pub fn formal_parameter(
        &mut self,
        span: Span,
        decorators: Key<'id, SubRange<Decorator>>,
        pattern: Key<'id, FormalParameterPattern>,
        type_annotation: Option<Key<'id, TsTypeAnnotation>>,
        initializer: Option<Key<'id, Expr>>,
        optional: bool,
    ) -> Key<'id, FormalParameter> {
        Key::new(self.inner.formal_parameter(
            span,
            (decorators).raw,
            (pattern).raw,
            (type_annotation).map(Key::into_raw),
            (initializer).map(Key::into_raw),
            optional,
        ))
    }
    #[inline(always)]
    pub fn formal_parameter_rest(
        &mut self,
        span: Span,
        decorators: Key<'id, SubRange<Decorator>>,
        argument: Key<'id, FormalParameterPattern>,
        type_annotation: Option<Key<'id, TsTypeAnnotation>>,
    ) -> Key<'id, FormalParameterRest> {
        Key::new(self.inner.formal_parameter_rest(
            span,
            (decorators).raw,
            (argument).raw,
            (type_annotation).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn array_expression(
        &mut self,
        span: Span,
        elements: Key<'id, SubRange<Option<Argument>>>,
    ) -> Key<'id, ArrayExpression> {
        Key::new(self.inner.array_expression(span, (elements).raw))
    }
    #[inline(always)]
    pub fn object_expression(
        &mut self,
        span: Span,
        properties: Key<'id, SubRange<ObjectPropertyKind>>,
    ) -> Key<'id, ObjectExpression> {
        Key::new(self.inner.object_expression(span, (properties).raw))
    }
    #[inline(always)]
    pub fn spread_element(
        &mut self,
        span: Span,
        argument: Key<'id, Expr>,
    ) -> Key<'id, SpreadElement> {
        Key::new(self.inner.spread_element(span, (argument).raw))
    }
    #[inline(always)]
    pub fn object_property(
        &mut self,
        span: Span,
        key: Key<'id, PropertyKey>,
        value: Key<'id, Expr>,
        kind: PropertyKind,
        method: bool,
        shorthand: bool,
        computed: bool,
    ) -> Key<'id, ObjectProperty> {
        Key::new(self.inner.object_property(
            span,
            (key).raw,
            (value).raw,
            kind,
            method,
            shorthand,
            computed,
        ))
    }
    #[inline(always)]
    pub fn parenthesized_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, ParenthesizedExpression> {
        Key::new(self.inner.parenthesized_expression(span, (expression).raw))
    }
    #[inline(always)]
    pub fn arrow_function_expression(
        &mut self,
        span: Span,
        expression: bool,
        r#async: bool,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        body: Key<'id, ArrowFunctionBody>,
    ) -> Key<'id, ArrowFunctionExpression> {
        Key::new(self.inner.arrow_function_expression(
            span,
            expression,
            r#async,
            (type_parameters).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
            (body).raw,
        ))
    }
    #[inline(always)]
    pub fn sequence_expression(
        &mut self,
        span: Span,
        expressions: Key<'id, SubRange<Expr>>,
    ) -> Key<'id, SequenceExpression> {
        Key::new(self.inner.sequence_expression(span, (expressions).raw))
    }
    #[inline(always)]
    pub fn member_expression(
        &mut self,
        span: Span,
        object: Key<'id, Expr>,
        property: Key<'id, PropertyKey>,
        computed: bool,
        optional: bool,
    ) -> Key<'id, MemberExpression> {
        Key::new(self.inner.member_expression(
            span,
            (object).raw,
            (property).raw,
            computed,
            optional,
        ))
    }
    #[inline(always)]
    pub fn call_expression(
        &mut self,
        span: Span,
        callee: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        arguments: Key<'id, SubRange<Argument>>,
        optional: bool,
        pure: bool,
    ) -> Key<'id, CallExpression> {
        Key::new(self.inner.call_expression(
            span,
            (callee).raw,
            (type_arguments).map(Key::into_raw),
            (arguments).raw,
            optional,
            pure,
        ))
    }
    #[inline(always)]
    pub fn chain_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, ChainExpression> {
        Key::new(self.inner.chain_expression(span, (expression).raw))
    }
    #[inline(always)]
    pub fn tagged_template_expression(
        &mut self,
        span: Span,
        tag: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        quasi: Key<'id, TemplateLiteral>,
    ) -> Key<'id, TaggedTemplateExpression> {
        Key::new(self.inner.tagged_template_expression(
            span,
            (tag).raw,
            (type_arguments).map(Key::into_raw),
            (quasi).raw,
        ))
    }
    #[inline(always)]
    pub fn new_expression(
        &mut self,
        span: Span,
        callee: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        arguments: Key<'id, SubRange<Argument>>,
    ) -> Key<'id, NewExpression> {
        Key::new(self.inner.new_expression(
            span,
            (callee).raw,
            (type_arguments).map(Key::into_raw),
            (arguments).raw,
        ))
    }
    #[inline(always)]
    pub fn await_expression(
        &mut self,
        span: Span,
        argument: Key<'id, Expr>,
    ) -> Key<'id, AwaitExpression> {
        Key::new(self.inner.await_expression(span, (argument).raw))
    }
    #[inline(always)]
    pub fn yield_expression(
        &mut self,
        span: Span,
        argument: Option<Key<'id, Expr>>,
        delegate: bool,
    ) -> Key<'id, YieldExpression> {
        Key::new(
            self.inner
                .yield_expression(span, (argument).map(Key::into_raw), delegate),
        )
    }
    #[inline(always)]
    pub fn meta_property(
        &mut self,
        span: Span,
        meta: Key<'id, IdentifierName>,
        property: Key<'id, IdentifierName>,
    ) -> Key<'id, MetaProperty> {
        Key::new(self.inner.meta_property(span, (meta).raw, (property).raw))
    }
    #[inline(always)]
    pub fn import_expression(
        &mut self,
        span: Span,
        source: Key<'id, Expr>,
        options: Option<Key<'id, Expr>>,
        phase: Option<ImportPhase>,
        sync: bool,
    ) -> Key<'id, ImportExpression> {
        Key::new(self.inner.import_expression(
            span,
            (source).raw,
            (options).map(Key::into_raw),
            phase,
            sync,
        ))
    }
    #[inline(always)]
    pub fn import_declaration(
        &mut self,
        span: Span,
        specifiers: Key<'id, SubRange<ImportDeclarationSpecifier>>,
        source: Key<'id, StringLiteral>,
        attributes: Key<'id, SubRange<ImportAttribute>>,
        phase: Option<ImportPhase>,
        import_kind: ImportOrExportKind,
    ) -> Key<'id, ImportDeclaration> {
        Key::new(self.inner.import_declaration(
            span,
            (specifiers).raw,
            (source).raw,
            (attributes).raw,
            phase,
            import_kind,
        ))
    }
    #[inline(always)]
    pub fn import_specifier(
        &mut self,
        span: Span,
        imported: Key<'id, ModuleExportName>,
        local: Key<'id, BindingIdentifier>,
        import_kind: ImportOrExportKind,
    ) -> Key<'id, ImportSpecifier> {
        Key::new(
            self.inner
                .import_specifier(span, (imported).raw, (local).raw, import_kind),
        )
    }
    #[inline(always)]
    pub fn import_default_specifier(
        &mut self,
        span: Span,
        local: Key<'id, BindingIdentifier>,
    ) -> Key<'id, ImportDefaultSpecifier> {
        Key::new(self.inner.import_default_specifier(span, (local).raw))
    }
    #[inline(always)]
    pub fn import_namespace_specifier(
        &mut self,
        span: Span,
        local: Key<'id, BindingIdentifier>,
    ) -> Key<'id, ImportNamespaceSpecifier> {
        Key::new(self.inner.import_namespace_specifier(span, (local).raw))
    }
    #[inline(always)]
    pub fn import_attribute(
        &mut self,
        span: Span,
        key: Key<'id, ModuleExportName>,
        value: Key<'id, StringLiteral>,
    ) -> Key<'id, ImportAttribute> {
        Key::new(self.inner.import_attribute(span, (key).raw, (value).raw))
    }
    #[inline(always)]
    pub fn export_named_declaration(
        &mut self,
        span: Span,
        declaration: Option<Key<'id, Decl>>,
        specifiers: Key<'id, SubRange<ExportSpecifier>>,
        source: Option<Key<'id, StringLiteral>>,
        attributes: Key<'id, SubRange<ImportAttribute>>,
        export_kind: ImportOrExportKind,
    ) -> Key<'id, ExportNamedDeclaration> {
        Key::new(self.inner.export_named_declaration(
            span,
            (declaration).map(Key::into_raw),
            (specifiers).raw,
            (source).map(Key::into_raw),
            (attributes).raw,
            export_kind,
        ))
    }
    #[inline(always)]
    pub fn export_default_declaration(
        &mut self,
        span: Span,
        declaration: Key<'id, ExportDefaultDeclarationKind>,
    ) -> Key<'id, ExportDefaultDeclaration> {
        Key::new(
            self.inner
                .export_default_declaration(span, (declaration).raw),
        )
    }
    #[inline(always)]
    pub fn export_all_declaration(
        &mut self,
        span: Span,
        exported: Option<Key<'id, ModuleExportName>>,
        source: Key<'id, StringLiteral>,
        attributes: Key<'id, SubRange<ImportAttribute>>,
        export_kind: ImportOrExportKind,
    ) -> Key<'id, ExportAllDeclaration> {
        Key::new(self.inner.export_all_declaration(
            span,
            (exported).map(Key::into_raw),
            (source).raw,
            (attributes).raw,
            export_kind,
        ))
    }
    #[inline(always)]
    pub fn export_specifier(
        &mut self,
        span: Span,
        local: Key<'id, ModuleExportName>,
        exported: Key<'id, ModuleExportName>,
        export_kind: ImportOrExportKind,
    ) -> Key<'id, ExportSpecifier> {
        Key::new(
            self.inner
                .export_specifier(span, (local).raw, (exported).raw, export_kind),
        )
    }
    #[inline(always)]
    pub fn hashbang(&mut self, span: Span, value: Key<'id, AstUtf8>) -> Key<'id, Hashbang> {
        Key::new(self.inner.hashbang(span, (value).raw))
    }
    #[inline(always)]
    pub fn ts_type_ts_any_keyword(&mut self, span: Span) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_any_keyword(span))
    }
    #[inline(always)]
    pub fn ts_type_ts_unknown_keyword(&mut self, span: Span) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_unknown_keyword(span))
    }
    #[inline(always)]
    pub fn ts_type_ts_never_keyword(&mut self, span: Span) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_never_keyword(span))
    }
    #[inline(always)]
    pub fn ts_type_ts_void_keyword(&mut self, span: Span) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_void_keyword(span))
    }
    #[inline(always)]
    pub fn ts_type_ts_null_keyword(&mut self, span: Span) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_null_keyword(span))
    }
    #[inline(always)]
    pub fn ts_type_ts_undefined_keyword(&mut self, span: Span) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_undefined_keyword(span))
    }
    #[inline(always)]
    pub fn ts_type_ts_string_keyword(&mut self, span: Span) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_string_keyword(span))
    }
    #[inline(always)]
    pub fn ts_type_ts_number_keyword(&mut self, span: Span) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_number_keyword(span))
    }
    #[inline(always)]
    pub fn ts_type_ts_big_int_keyword(&mut self, span: Span) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_big_int_keyword(span))
    }
    #[inline(always)]
    pub fn ts_type_ts_boolean_keyword(&mut self, span: Span) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_boolean_keyword(span))
    }
    #[inline(always)]
    pub fn ts_type_ts_symbol_keyword(&mut self, span: Span) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_symbol_keyword(span))
    }
    #[inline(always)]
    pub fn ts_type_ts_object_keyword(&mut self, span: Span) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_object_keyword(span))
    }
    #[inline(always)]
    pub fn ts_type_ts_intrinsic_keyword(&mut self, span: Span) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_intrinsic_keyword(span))
    }
    #[inline(always)]
    pub fn ts_type_ts_this_type(&mut self, span: Span) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_this_type(span))
    }
    #[inline(always)]
    pub fn ts_type_ts_type_reference(
        &mut self,
        span: Span,
        type_name: Key<'id, TsTypeName>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
    ) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_type_reference(
            span,
            (type_name).raw,
            (type_arguments).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn ts_type_ts_type_query(
        &mut self,
        span: Span,
        expr_name: Key<'id, TsTypeQueryExprName>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
    ) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_type_query(
            span,
            (expr_name).raw,
            (type_arguments).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn ts_type_ts_import_type(
        &mut self,
        span: Span,
        source: Key<'id, StringLiteral>,
        options: Option<Key<'id, Expr>>,
        qualifier: Option<Key<'id, TsImportTypeQualifier>>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
    ) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_import_type(
            span,
            (source).raw,
            (options).map(Key::into_raw),
            (qualifier).map(Key::into_raw),
            (type_arguments).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn ts_type_ts_literal_type(
        &mut self,
        span: Span,
        literal: Key<'id, TsLiteral>,
    ) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_literal_type(span, (literal).raw))
    }
    #[inline(always)]
    pub fn ts_type_ts_template_literal_type(
        &mut self,
        span: Span,
        quasis: Key<'id, SubRange<TemplateElement>>,
        types: Key<'id, SubRange<TsType>>,
    ) -> Key<'id, TsType> {
        Key::new(
            self.inner
                .ts_type_ts_template_literal_type(span, (quasis).raw, (types).raw),
        )
    }
    #[inline(always)]
    pub fn ts_type_ts_array_type(
        &mut self,
        span: Span,
        element_type: Key<'id, TsType>,
    ) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_array_type(span, (element_type).raw))
    }
    #[inline(always)]
    pub fn ts_type_ts_indexed_access_type(
        &mut self,
        span: Span,
        object_type: Key<'id, TsType>,
        index_type: Key<'id, TsType>,
    ) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_indexed_access_type(
            span,
            (object_type).raw,
            (index_type).raw,
        ))
    }
    #[inline(always)]
    pub fn ts_type_ts_tuple_type(
        &mut self,
        span: Span,
        element_types: Key<'id, SubRange<TsTupleElement>>,
    ) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_tuple_type(span, (element_types).raw))
    }
    #[inline(always)]
    pub fn ts_type_ts_optional_type(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, TsType> {
        Key::new(
            self.inner
                .ts_type_ts_optional_type(span, (type_annotation).raw),
        )
    }
    #[inline(always)]
    pub fn ts_type_ts_rest_type(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsTupleElement>,
    ) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_rest_type(span, (type_annotation).raw))
    }
    #[inline(always)]
    pub fn ts_type_ts_js_doc_nullable_type(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
        postfix: bool,
    ) -> Key<'id, TsType> {
        Key::new(
            self.inner
                .ts_type_ts_js_doc_nullable_type(span, (type_annotation).raw, postfix),
        )
    }
    #[inline(always)]
    pub fn ts_type_ts_js_doc_non_nullable_type(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
        postfix: bool,
    ) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_js_doc_non_nullable_type(
            span,
            (type_annotation).raw,
            postfix,
        ))
    }
    #[inline(always)]
    pub fn ts_type_ts_js_doc_unknown_type(&mut self, span: Span) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_js_doc_unknown_type(span))
    }
    #[inline(always)]
    pub fn ts_type_ts_union_type(
        &mut self,
        span: Span,
        types: Key<'id, SubRange<TsType>>,
    ) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_union_type(span, (types).raw))
    }
    #[inline(always)]
    pub fn ts_type_ts_intersection_type(
        &mut self,
        span: Span,
        types: Key<'id, SubRange<TsType>>,
    ) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_intersection_type(span, (types).raw))
    }
    #[inline(always)]
    pub fn ts_type_ts_conditional_type(
        &mut self,
        span: Span,
        check_type: Key<'id, TsType>,
        extends_type: Key<'id, TsType>,
        true_type: Key<'id, TsType>,
        false_type: Key<'id, TsType>,
    ) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_conditional_type(
            span,
            (check_type).raw,
            (extends_type).raw,
            (true_type).raw,
            (false_type).raw,
        ))
    }
    #[inline(always)]
    pub fn ts_type_ts_infer_type(
        &mut self,
        span: Span,
        type_parameter: Key<'id, TsTypeParameter>,
    ) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_infer_type(span, (type_parameter).raw))
    }
    #[inline(always)]
    pub fn ts_type_ts_type_operator(
        &mut self,
        span: Span,
        operator: TsTypeOperatorKind,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, TsType> {
        Key::new(
            self.inner
                .ts_type_ts_type_operator(span, operator, (type_annotation).raw),
        )
    }
    #[inline(always)]
    pub fn ts_type_ts_parenthesized_type(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, TsType> {
        Key::new(
            self.inner
                .ts_type_ts_parenthesized_type(span, (type_annotation).raw),
        )
    }
    #[inline(always)]
    pub fn ts_type_ts_function_type(
        &mut self,
        span: Span,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        this_param: Option<Key<'id, TsThisParameter>>,
        params: Key<'id, FormalParameters>,
        return_type: Key<'id, TsTypeAnnotation>,
    ) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_function_type(
            span,
            (type_parameters).map(Key::into_raw),
            (this_param).map(Key::into_raw),
            (params).raw,
            (return_type).raw,
        ))
    }
    #[inline(always)]
    pub fn ts_type_ts_constructor_type(
        &mut self,
        span: Span,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        params: Key<'id, FormalParameters>,
        return_type: Key<'id, TsTypeAnnotation>,
        r#abstract: bool,
    ) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_constructor_type(
            span,
            (type_parameters).map(Key::into_raw),
            (params).raw,
            (return_type).raw,
            r#abstract,
        ))
    }
    #[inline(always)]
    pub fn ts_type_ts_type_predicate(
        &mut self,
        span: Span,
        parameter_name: Key<'id, TsTypePredicateName>,
        type_annotation: Option<Key<'id, TsTypeAnnotation>>,
        asserts: bool,
    ) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_type_predicate(
            span,
            (parameter_name).raw,
            (type_annotation).map(Key::into_raw),
            asserts,
        ))
    }
    #[inline(always)]
    pub fn ts_type_ts_type_literal(
        &mut self,
        span: Span,
        members: Key<'id, SubRange<TsTypeElement>>,
    ) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_type_literal(span, (members).raw))
    }
    #[inline(always)]
    pub fn ts_type_ts_mapped_type(
        &mut self,
        span: Span,
        key: Key<'id, BindingIdentifier>,
        constraint: Key<'id, TsType>,
        name_type: Option<Key<'id, TsType>>,
        type_annotation: Option<Key<'id, TsType>>,
        optional: TsMappedTypeModifier,
        readonly: TsMappedTypeModifier,
    ) -> Key<'id, TsType> {
        Key::new(self.inner.ts_type_ts_mapped_type(
            span,
            (key).raw,
            (constraint).raw,
            (name_type).map(Key::into_raw),
            (type_annotation).map(Key::into_raw),
            optional,
            readonly,
        ))
    }
    #[inline(always)]
    pub fn ts_type_name_identifier_reference(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, TsTypeName> {
        Key::new(
            self.inner
                .ts_type_name_identifier_reference(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn ts_type_name_ts_qualified_name(
        &mut self,
        span: Span,
        left: Key<'id, TsQualifiedNameLeft>,
        right: Key<'id, IdentifierName>,
    ) -> Key<'id, TsTypeName> {
        Key::new(
            self.inner
                .ts_type_name_ts_qualified_name(span, (left).raw, (right).raw),
        )
    }
    #[inline(always)]
    pub fn ts_qualified_name_left_identifier_reference(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, TsQualifiedNameLeft> {
        Key::new(
            self.inner
                .ts_qualified_name_left_identifier_reference(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn ts_qualified_name_left_identifier_name(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, TsQualifiedNameLeft> {
        Key::new(
            self.inner
                .ts_qualified_name_left_identifier_name(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn ts_qualified_name_left_binding_identifier(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, TsQualifiedNameLeft> {
        Key::new(
            self.inner
                .ts_qualified_name_left_binding_identifier(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn ts_qualified_name_left_this_expression(
        &mut self,
        span: Span,
    ) -> Key<'id, TsQualifiedNameLeft> {
        Key::new(self.inner.ts_qualified_name_left_this_expression(span))
    }
    #[inline(always)]
    pub fn ts_qualified_name_left_ts_qualified_name(
        &mut self,
        span: Span,
        left: Key<'id, TsQualifiedNameLeft>,
        right: Key<'id, IdentifierName>,
    ) -> Key<'id, TsQualifiedNameLeft> {
        Key::new(
            self.inner
                .ts_qualified_name_left_ts_qualified_name(span, (left).raw, (right).raw),
        )
    }
    #[inline(always)]
    pub fn ts_import_type_qualifier_identifier_name(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, TsImportTypeQualifier> {
        Key::new(
            self.inner
                .ts_import_type_qualifier_identifier_name(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn ts_import_type_qualifier_ts_qualified_name(
        &mut self,
        span: Span,
        left: Key<'id, TsQualifiedNameLeft>,
        right: Key<'id, IdentifierName>,
    ) -> Key<'id, TsImportTypeQualifier> {
        Key::new(self.inner.ts_import_type_qualifier_ts_qualified_name(
            span,
            (left).raw,
            (right).raw,
        ))
    }
    #[inline(always)]
    pub fn ts_type_query_expr_name_ts_type_name_identifier_reference(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, TsTypeQueryExprName> {
        Key::new(
            self.inner
                .ts_type_query_expr_name_ts_type_name_identifier_reference(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn ts_type_query_expr_name_ts_type_name_ts_qualified_name(
        &mut self,
        span: Span,
        left: Key<'id, TsQualifiedNameLeft>,
        right: Key<'id, IdentifierName>,
    ) -> Key<'id, TsTypeQueryExprName> {
        Key::new(
            self.inner
                .ts_type_query_expr_name_ts_type_name_ts_qualified_name(
                    span,
                    (left).raw,
                    (right).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn ts_type_query_expr_name_this_expression(
        &mut self,
        span: Span,
    ) -> Key<'id, TsTypeQueryExprName> {
        Key::new(self.inner.ts_type_query_expr_name_this_expression(span))
    }
    #[inline(always)]
    pub fn ts_type_query_expr_name_ts_import_type(
        &mut self,
        span: Span,
        source: Key<'id, StringLiteral>,
        options: Option<Key<'id, Expr>>,
        qualifier: Option<Key<'id, TsImportTypeQualifier>>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
    ) -> Key<'id, TsTypeQueryExprName> {
        Key::new(self.inner.ts_type_query_expr_name_ts_import_type(
            span,
            (source).raw,
            (options).map(Key::into_raw),
            (qualifier).map(Key::into_raw),
            (type_arguments).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn ts_literal_string_literal(
        &mut self,
        span: Span,
        value: Key<'id, AstWtf8>,
        raw: Key<'id, AstUtf8>,
    ) -> Key<'id, TsLiteral> {
        Key::new(
            self.inner
                .ts_literal_string_literal(span, (value).raw, (raw).raw),
        )
    }
    #[inline(always)]
    pub fn ts_literal_numeric_literal(
        &mut self,
        span: Span,
        value: f64,
        raw: Option<Key<'id, AstUtf8>>,
    ) -> Key<'id, TsLiteral> {
        Key::new(
            self.inner
                .ts_literal_numeric_literal(span, value, (raw).map(Key::into_raw)),
        )
    }
    #[inline(always)]
    pub fn ts_literal_big_int_literal(
        &mut self,
        span: Span,
        raw: Key<'id, AstUtf8>,
    ) -> Key<'id, TsLiteral> {
        Key::new(self.inner.ts_literal_big_int_literal(span, (raw).raw))
    }
    #[inline(always)]
    pub fn ts_literal_boolean_literal(&mut self, span: Span, value: bool) -> Key<'id, TsLiteral> {
        Key::new(self.inner.ts_literal_boolean_literal(span, value))
    }
    #[inline(always)]
    pub fn ts_literal_template_literal(
        &mut self,
        span: Span,
        quasis: Key<'id, SubRange<TemplateElement>>,
        expressions: Key<'id, SubRange<Expr>>,
    ) -> Key<'id, TsLiteral> {
        Key::new(
            self.inner
                .ts_literal_template_literal(span, (quasis).raw, (expressions).raw),
        )
    }
    #[inline(always)]
    pub fn ts_literal_unary_expression(
        &mut self,
        span: Span,
        argument: Key<'id, Expr>,
        operator: UnaryOperator,
    ) -> Key<'id, TsLiteral> {
        Key::new(
            self.inner
                .ts_literal_unary_expression(span, (argument).raw, operator),
        )
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_any_keyword(
        &mut self,
        span: Span,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_type_ts_any_keyword(span))
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_unknown_keyword(
        &mut self,
        span: Span,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_type_ts_unknown_keyword(span))
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_never_keyword(
        &mut self,
        span: Span,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_type_ts_never_keyword(span))
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_void_keyword(
        &mut self,
        span: Span,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_type_ts_void_keyword(span))
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_null_keyword(
        &mut self,
        span: Span,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_type_ts_null_keyword(span))
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_undefined_keyword(
        &mut self,
        span: Span,
    ) -> Key<'id, TsTupleElement> {
        Key::new(
            self.inner
                .ts_tuple_element_ts_type_ts_undefined_keyword(span),
        )
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_string_keyword(
        &mut self,
        span: Span,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_type_ts_string_keyword(span))
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_number_keyword(
        &mut self,
        span: Span,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_type_ts_number_keyword(span))
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_big_int_keyword(
        &mut self,
        span: Span,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_type_ts_big_int_keyword(span))
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_boolean_keyword(
        &mut self,
        span: Span,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_type_ts_boolean_keyword(span))
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_symbol_keyword(
        &mut self,
        span: Span,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_type_ts_symbol_keyword(span))
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_object_keyword(
        &mut self,
        span: Span,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_type_ts_object_keyword(span))
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_intrinsic_keyword(
        &mut self,
        span: Span,
    ) -> Key<'id, TsTupleElement> {
        Key::new(
            self.inner
                .ts_tuple_element_ts_type_ts_intrinsic_keyword(span),
        )
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_this_type(
        &mut self,
        span: Span,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_type_ts_this_type(span))
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_type_reference(
        &mut self,
        span: Span,
        type_name: Key<'id, TsTypeName>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_type_ts_type_reference(
            span,
            (type_name).raw,
            (type_arguments).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_type_query(
        &mut self,
        span: Span,
        expr_name: Key<'id, TsTypeQueryExprName>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_type_ts_type_query(
            span,
            (expr_name).raw,
            (type_arguments).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_import_type(
        &mut self,
        span: Span,
        source: Key<'id, StringLiteral>,
        options: Option<Key<'id, Expr>>,
        qualifier: Option<Key<'id, TsImportTypeQualifier>>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_type_ts_import_type(
            span,
            (source).raw,
            (options).map(Key::into_raw),
            (qualifier).map(Key::into_raw),
            (type_arguments).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_literal_type(
        &mut self,
        span: Span,
        literal: Key<'id, TsLiteral>,
    ) -> Key<'id, TsTupleElement> {
        Key::new(
            self.inner
                .ts_tuple_element_ts_type_ts_literal_type(span, (literal).raw),
        )
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_template_literal_type(
        &mut self,
        span: Span,
        quasis: Key<'id, SubRange<TemplateElement>>,
        types: Key<'id, SubRange<TsType>>,
    ) -> Key<'id, TsTupleElement> {
        Key::new(
            self.inner
                .ts_tuple_element_ts_type_ts_template_literal_type(span, (quasis).raw, (types).raw),
        )
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_array_type(
        &mut self,
        span: Span,
        element_type: Key<'id, TsType>,
    ) -> Key<'id, TsTupleElement> {
        Key::new(
            self.inner
                .ts_tuple_element_ts_type_ts_array_type(span, (element_type).raw),
        )
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_indexed_access_type(
        &mut self,
        span: Span,
        object_type: Key<'id, TsType>,
        index_type: Key<'id, TsType>,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_type_ts_indexed_access_type(
            span,
            (object_type).raw,
            (index_type).raw,
        ))
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_tuple_type(
        &mut self,
        span: Span,
        element_types: Key<'id, SubRange<TsTupleElement>>,
    ) -> Key<'id, TsTupleElement> {
        Key::new(
            self.inner
                .ts_tuple_element_ts_type_ts_tuple_type(span, (element_types).raw),
        )
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_optional_type(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, TsTupleElement> {
        Key::new(
            self.inner
                .ts_tuple_element_ts_type_ts_optional_type(span, (type_annotation).raw),
        )
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_rest_type(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsTupleElement>,
    ) -> Key<'id, TsTupleElement> {
        Key::new(
            self.inner
                .ts_tuple_element_ts_type_ts_rest_type(span, (type_annotation).raw),
        )
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_js_doc_nullable_type(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
        postfix: bool,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_type_ts_js_doc_nullable_type(
            span,
            (type_annotation).raw,
            postfix,
        ))
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_js_doc_non_nullable_type(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
        postfix: bool,
    ) -> Key<'id, TsTupleElement> {
        Key::new(
            self.inner
                .ts_tuple_element_ts_type_ts_js_doc_non_nullable_type(
                    span,
                    (type_annotation).raw,
                    postfix,
                ),
        )
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_js_doc_unknown_type(
        &mut self,
        span: Span,
    ) -> Key<'id, TsTupleElement> {
        Key::new(
            self.inner
                .ts_tuple_element_ts_type_ts_js_doc_unknown_type(span),
        )
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_union_type(
        &mut self,
        span: Span,
        types: Key<'id, SubRange<TsType>>,
    ) -> Key<'id, TsTupleElement> {
        Key::new(
            self.inner
                .ts_tuple_element_ts_type_ts_union_type(span, (types).raw),
        )
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_intersection_type(
        &mut self,
        span: Span,
        types: Key<'id, SubRange<TsType>>,
    ) -> Key<'id, TsTupleElement> {
        Key::new(
            self.inner
                .ts_tuple_element_ts_type_ts_intersection_type(span, (types).raw),
        )
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_conditional_type(
        &mut self,
        span: Span,
        check_type: Key<'id, TsType>,
        extends_type: Key<'id, TsType>,
        true_type: Key<'id, TsType>,
        false_type: Key<'id, TsType>,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_type_ts_conditional_type(
            span,
            (check_type).raw,
            (extends_type).raw,
            (true_type).raw,
            (false_type).raw,
        ))
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_infer_type(
        &mut self,
        span: Span,
        type_parameter: Key<'id, TsTypeParameter>,
    ) -> Key<'id, TsTupleElement> {
        Key::new(
            self.inner
                .ts_tuple_element_ts_type_ts_infer_type(span, (type_parameter).raw),
        )
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_type_operator(
        &mut self,
        span: Span,
        operator: TsTypeOperatorKind,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_type_ts_type_operator(
            span,
            operator,
            (type_annotation).raw,
        ))
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_parenthesized_type(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, TsTupleElement> {
        Key::new(
            self.inner
                .ts_tuple_element_ts_type_ts_parenthesized_type(span, (type_annotation).raw),
        )
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_function_type(
        &mut self,
        span: Span,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        this_param: Option<Key<'id, TsThisParameter>>,
        params: Key<'id, FormalParameters>,
        return_type: Key<'id, TsTypeAnnotation>,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_type_ts_function_type(
            span,
            (type_parameters).map(Key::into_raw),
            (this_param).map(Key::into_raw),
            (params).raw,
            (return_type).raw,
        ))
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_constructor_type(
        &mut self,
        span: Span,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        params: Key<'id, FormalParameters>,
        return_type: Key<'id, TsTypeAnnotation>,
        r#abstract: bool,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_type_ts_constructor_type(
            span,
            (type_parameters).map(Key::into_raw),
            (params).raw,
            (return_type).raw,
            r#abstract,
        ))
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_type_predicate(
        &mut self,
        span: Span,
        parameter_name: Key<'id, TsTypePredicateName>,
        type_annotation: Option<Key<'id, TsTypeAnnotation>>,
        asserts: bool,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_type_ts_type_predicate(
            span,
            (parameter_name).raw,
            (type_annotation).map(Key::into_raw),
            asserts,
        ))
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_type_literal(
        &mut self,
        span: Span,
        members: Key<'id, SubRange<TsTypeElement>>,
    ) -> Key<'id, TsTupleElement> {
        Key::new(
            self.inner
                .ts_tuple_element_ts_type_ts_type_literal(span, (members).raw),
        )
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_type_ts_mapped_type(
        &mut self,
        span: Span,
        key: Key<'id, BindingIdentifier>,
        constraint: Key<'id, TsType>,
        name_type: Option<Key<'id, TsType>>,
        type_annotation: Option<Key<'id, TsType>>,
        optional: TsMappedTypeModifier,
        readonly: TsMappedTypeModifier,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_type_ts_mapped_type(
            span,
            (key).raw,
            (constraint).raw,
            (name_type).map(Key::into_raw),
            (type_annotation).map(Key::into_raw),
            optional,
            readonly,
        ))
    }
    #[inline(always)]
    pub fn ts_tuple_element_ts_named_tuple_member(
        &mut self,
        span: Span,
        label: Key<'id, IdentifierName>,
        element_type: Key<'id, TsType>,
        optional: bool,
    ) -> Key<'id, TsTupleElement> {
        Key::new(self.inner.ts_tuple_element_ts_named_tuple_member(
            span,
            (label).raw,
            (element_type).raw,
            optional,
        ))
    }
    #[inline(always)]
    pub fn ts_type_element_ts_property_signature(
        &mut self,
        span: Span,
        key: Key<'id, PropertyKey>,
        type_annotation: Option<Key<'id, TsTypeAnnotation>>,
        computed: bool,
        optional: bool,
        readonly: bool,
    ) -> Key<'id, TsTypeElement> {
        Key::new(self.inner.ts_type_element_ts_property_signature(
            span,
            (key).raw,
            (type_annotation).map(Key::into_raw),
            computed,
            optional,
            readonly,
        ))
    }
    #[inline(always)]
    pub fn ts_type_element_ts_method_signature(
        &mut self,
        span: Span,
        key: Key<'id, PropertyKey>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        this_param: Option<Key<'id, TsThisParameter>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        kind: TsMethodSignatureKind,
        computed: bool,
        optional: bool,
    ) -> Key<'id, TsTypeElement> {
        Key::new(self.inner.ts_type_element_ts_method_signature(
            span,
            (key).raw,
            (type_parameters).map(Key::into_raw),
            (this_param).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
            kind,
            computed,
            optional,
        ))
    }
    #[inline(always)]
    pub fn ts_type_element_ts_call_signature_declaration(
        &mut self,
        span: Span,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        this_param: Option<Key<'id, TsThisParameter>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
    ) -> Key<'id, TsTypeElement> {
        Key::new(self.inner.ts_type_element_ts_call_signature_declaration(
            span,
            (type_parameters).map(Key::into_raw),
            (this_param).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn ts_type_element_ts_construct_signature_declaration(
        &mut self,
        span: Span,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
    ) -> Key<'id, TsTypeElement> {
        Key::new(
            self.inner
                .ts_type_element_ts_construct_signature_declaration(
                    span,
                    (type_parameters).map(Key::into_raw),
                    (params).raw,
                    (return_type).map(Key::into_raw),
                ),
        )
    }
    #[inline(always)]
    pub fn ts_type_element_ts_index_signature(
        &mut self,
        span: Span,
        parameters: Key<'id, SubRange<TsIndexSignatureParameter>>,
        type_annotation: Key<'id, TsTypeAnnotation>,
        readonly: bool,
        r#static: bool,
    ) -> Key<'id, TsTypeElement> {
        Key::new(self.inner.ts_type_element_ts_index_signature(
            span,
            (parameters).raw,
            (type_annotation).raw,
            readonly,
            r#static,
        ))
    }
    #[inline(always)]
    pub fn ts_type_predicate_name_identifier_name(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, TsTypePredicateName> {
        Key::new(
            self.inner
                .ts_type_predicate_name_identifier_name(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn ts_type_predicate_name_ts_this_type(
        &mut self,
        span: Span,
    ) -> Key<'id, TsTypePredicateName> {
        Key::new(self.inner.ts_type_predicate_name_ts_this_type(span))
    }
    #[inline(always)]
    pub fn ts_enum_member_name_identifier_name(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, TsEnumMemberName> {
        Key::new(
            self.inner
                .ts_enum_member_name_identifier_name(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn ts_enum_member_name_string_literal(
        &mut self,
        span: Span,
        value: Key<'id, AstWtf8>,
        raw: Key<'id, AstUtf8>,
    ) -> Key<'id, TsEnumMemberName> {
        Key::new(
            self.inner
                .ts_enum_member_name_string_literal(span, (value).raw, (raw).raw),
        )
    }
    #[inline(always)]
    pub fn ts_enum_member_name_template_literal(
        &mut self,
        span: Span,
        quasis: Key<'id, SubRange<TemplateElement>>,
        expressions: Key<'id, SubRange<Expr>>,
    ) -> Key<'id, TsEnumMemberName> {
        Key::new(self.inner.ts_enum_member_name_template_literal(
            span,
            (quasis).raw,
            (expressions).raw,
        ))
    }
    #[inline(always)]
    pub fn ts_module_name_binding_identifier(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, TsModuleName> {
        Key::new(
            self.inner
                .ts_module_name_binding_identifier(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn ts_module_name_string_literal(
        &mut self,
        span: Span,
        value: Key<'id, AstWtf8>,
        raw: Key<'id, AstUtf8>,
    ) -> Key<'id, TsModuleName> {
        Key::new(
            self.inner
                .ts_module_name_string_literal(span, (value).raw, (raw).raw),
        )
    }
    #[inline(always)]
    pub fn ts_module_name_ts_qualified_name(
        &mut self,
        span: Span,
        left: Key<'id, TsQualifiedNameLeft>,
        right: Key<'id, IdentifierName>,
    ) -> Key<'id, TsModuleName> {
        Key::new(
            self.inner
                .ts_module_name_ts_qualified_name(span, (left).raw, (right).raw),
        )
    }
    #[inline(always)]
    pub fn ts_module_body_ts_module_block(
        &mut self,
        span: Span,
        directives: Key<'id, SubRange<Directive>>,
        body: Key<'id, SubRange<Stmt>>,
    ) -> Key<'id, TsModuleBody> {
        Key::new(
            self.inner
                .ts_module_body_ts_module_block(span, (directives).raw, (body).raw),
        )
    }
    #[inline(always)]
    pub fn ts_module_body_ts_module_declaration(
        &mut self,
        span: Span,
        id: Key<'id, TsModuleName>,
        attributes: Option<Key<'id, TsTypeLiteral>>,
        body: Option<Key<'id, TsModuleBody>>,
        kind: TsModuleDeclarationKind,
        declare: bool,
    ) -> Key<'id, TsModuleBody> {
        Key::new(self.inner.ts_module_body_ts_module_declaration(
            span,
            (id).raw,
            (attributes).map(Key::into_raw),
            (body).map(Key::into_raw),
            kind,
            declare,
        ))
    }
    #[inline(always)]
    pub fn ts_module_reference_ts_type_name_identifier_reference(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, TsModuleReference> {
        Key::new(
            self.inner
                .ts_module_reference_ts_type_name_identifier_reference(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn ts_module_reference_ts_type_name_ts_qualified_name(
        &mut self,
        span: Span,
        left: Key<'id, TsQualifiedNameLeft>,
        right: Key<'id, IdentifierName>,
    ) -> Key<'id, TsModuleReference> {
        Key::new(
            self.inner
                .ts_module_reference_ts_type_name_ts_qualified_name(span, (left).raw, (right).raw),
        )
    }
    #[inline(always)]
    pub fn ts_module_reference_ts_external_module_reference(
        &mut self,
        span: Span,
        expression: Key<'id, StringLiteral>,
    ) -> Key<'id, TsModuleReference> {
        Key::new(
            self.inner
                .ts_module_reference_ts_external_module_reference(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn ts_function(
        &mut self,
        span: Span,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        this_param: Option<Key<'id, TsThisParameter>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        generator: bool,
        r#async: bool,
        declare: bool,
    ) -> Key<'id, TsFunction> {
        Key::new(self.inner.ts_function(
            span,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (this_param).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
            generator,
            r#async,
            declare,
        ))
    }
    #[inline(always)]
    pub fn ts_method_definition(
        &mut self,
        span: Span,
        decorators: Key<'id, SubRange<Decorator>>,
        key: Key<'id, PropertyKey>,
        value: Key<'id, TsFunction>,
        kind: MethodDefinitionKind,
        computed: bool,
        r#static: bool,
        r#override: bool,
        optional: bool,
        r#abstract: bool,
        accessibility: Accessibility,
    ) -> Key<'id, TsMethodDefinition> {
        Key::new(self.inner.ts_method_definition(
            span,
            (decorators).raw,
            (key).raw,
            (value).raw,
            kind,
            computed,
            r#static,
            r#override,
            optional,
            r#abstract,
            accessibility,
        ))
    }
    #[inline(always)]
    pub fn ts_type_annotation(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, TsTypeAnnotation> {
        Key::new(self.inner.ts_type_annotation(span, (type_annotation).raw))
    }
    #[inline(always)]
    pub fn ts_any_keyword(&mut self, span: Span) -> Key<'id, TsAnyKeyword> {
        Key::new(self.inner.ts_any_keyword(span))
    }
    #[inline(always)]
    pub fn ts_unknown_keyword(&mut self, span: Span) -> Key<'id, TsUnknownKeyword> {
        Key::new(self.inner.ts_unknown_keyword(span))
    }
    #[inline(always)]
    pub fn ts_never_keyword(&mut self, span: Span) -> Key<'id, TsNeverKeyword> {
        Key::new(self.inner.ts_never_keyword(span))
    }
    #[inline(always)]
    pub fn ts_void_keyword(&mut self, span: Span) -> Key<'id, TsVoidKeyword> {
        Key::new(self.inner.ts_void_keyword(span))
    }
    #[inline(always)]
    pub fn ts_null_keyword(&mut self, span: Span) -> Key<'id, TsNullKeyword> {
        Key::new(self.inner.ts_null_keyword(span))
    }
    #[inline(always)]
    pub fn ts_undefined_keyword(&mut self, span: Span) -> Key<'id, TsUndefinedKeyword> {
        Key::new(self.inner.ts_undefined_keyword(span))
    }
    #[inline(always)]
    pub fn ts_string_keyword(&mut self, span: Span) -> Key<'id, TsStringKeyword> {
        Key::new(self.inner.ts_string_keyword(span))
    }
    #[inline(always)]
    pub fn ts_number_keyword(&mut self, span: Span) -> Key<'id, TsNumberKeyword> {
        Key::new(self.inner.ts_number_keyword(span))
    }
    #[inline(always)]
    pub fn ts_big_int_keyword(&mut self, span: Span) -> Key<'id, TsBigIntKeyword> {
        Key::new(self.inner.ts_big_int_keyword(span))
    }
    #[inline(always)]
    pub fn ts_boolean_keyword(&mut self, span: Span) -> Key<'id, TsBooleanKeyword> {
        Key::new(self.inner.ts_boolean_keyword(span))
    }
    #[inline(always)]
    pub fn ts_symbol_keyword(&mut self, span: Span) -> Key<'id, TsSymbolKeyword> {
        Key::new(self.inner.ts_symbol_keyword(span))
    }
    #[inline(always)]
    pub fn ts_object_keyword(&mut self, span: Span) -> Key<'id, TsObjectKeyword> {
        Key::new(self.inner.ts_object_keyword(span))
    }
    #[inline(always)]
    pub fn ts_intrinsic_keyword(&mut self, span: Span) -> Key<'id, TsIntrinsicKeyword> {
        Key::new(self.inner.ts_intrinsic_keyword(span))
    }
    #[inline(always)]
    pub fn ts_this_type(&mut self, span: Span) -> Key<'id, TsThisType> {
        Key::new(self.inner.ts_this_type(span))
    }
    #[inline(always)]
    pub fn ts_type_reference(
        &mut self,
        span: Span,
        type_name: Key<'id, TsTypeName>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
    ) -> Key<'id, TsTypeReference> {
        Key::new(self.inner.ts_type_reference(
            span,
            (type_name).raw,
            (type_arguments).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn ts_qualified_name(
        &mut self,
        span: Span,
        left: Key<'id, TsQualifiedNameLeft>,
        right: Key<'id, IdentifierName>,
    ) -> Key<'id, TsQualifiedName> {
        Key::new(self.inner.ts_qualified_name(span, (left).raw, (right).raw))
    }
    #[inline(always)]
    pub fn ts_type_query(
        &mut self,
        span: Span,
        expr_name: Key<'id, TsTypeQueryExprName>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
    ) -> Key<'id, TsTypeQuery> {
        Key::new(self.inner.ts_type_query(
            span,
            (expr_name).raw,
            (type_arguments).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn ts_import_type(
        &mut self,
        span: Span,
        source: Key<'id, StringLiteral>,
        options: Option<Key<'id, Expr>>,
        qualifier: Option<Key<'id, TsImportTypeQualifier>>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
    ) -> Key<'id, TsImportType> {
        Key::new(self.inner.ts_import_type(
            span,
            (source).raw,
            (options).map(Key::into_raw),
            (qualifier).map(Key::into_raw),
            (type_arguments).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn ts_type_parameter(
        &mut self,
        span: Span,
        name: Key<'id, BindingIdentifier>,
        constraint: Option<Key<'id, TsType>>,
        default: Option<Key<'id, TsType>>,
        r#in: bool,
        out: bool,
        r#const: bool,
    ) -> Key<'id, TsTypeParameter> {
        Key::new(self.inner.ts_type_parameter(
            span,
            (name).raw,
            (constraint).map(Key::into_raw),
            (default).map(Key::into_raw),
            r#in,
            out,
            r#const,
        ))
    }
    #[inline(always)]
    pub fn ts_type_parameter_declaration(
        &mut self,
        span: Span,
        params: Key<'id, SubRange<TsTypeParameter>>,
    ) -> Key<'id, TsTypeParameterDeclaration> {
        Key::new(self.inner.ts_type_parameter_declaration(span, (params).raw))
    }
    #[inline(always)]
    pub fn ts_type_parameter_instantiation(
        &mut self,
        span: Span,
        params: Key<'id, SubRange<TsType>>,
    ) -> Key<'id, TsTypeParameterInstantiation> {
        Key::new(
            self.inner
                .ts_type_parameter_instantiation(span, (params).raw),
        )
    }
    #[inline(always)]
    pub fn ts_literal_type(
        &mut self,
        span: Span,
        literal: Key<'id, TsLiteral>,
    ) -> Key<'id, TsLiteralType> {
        Key::new(self.inner.ts_literal_type(span, (literal).raw))
    }
    #[inline(always)]
    pub fn ts_template_literal_type(
        &mut self,
        span: Span,
        quasis: Key<'id, SubRange<TemplateElement>>,
        types: Key<'id, SubRange<TsType>>,
    ) -> Key<'id, TsTemplateLiteralType> {
        Key::new(
            self.inner
                .ts_template_literal_type(span, (quasis).raw, (types).raw),
        )
    }
    #[inline(always)]
    pub fn ts_array_type(
        &mut self,
        span: Span,
        element_type: Key<'id, TsType>,
    ) -> Key<'id, TsArrayType> {
        Key::new(self.inner.ts_array_type(span, (element_type).raw))
    }
    #[inline(always)]
    pub fn ts_indexed_access_type(
        &mut self,
        span: Span,
        object_type: Key<'id, TsType>,
        index_type: Key<'id, TsType>,
    ) -> Key<'id, TsIndexedAccessType> {
        Key::new(
            self.inner
                .ts_indexed_access_type(span, (object_type).raw, (index_type).raw),
        )
    }
    #[inline(always)]
    pub fn ts_tuple_type(
        &mut self,
        span: Span,
        element_types: Key<'id, SubRange<TsTupleElement>>,
    ) -> Key<'id, TsTupleType> {
        Key::new(self.inner.ts_tuple_type(span, (element_types).raw))
    }
    #[inline(always)]
    pub fn ts_named_tuple_member(
        &mut self,
        span: Span,
        label: Key<'id, IdentifierName>,
        element_type: Key<'id, TsType>,
        optional: bool,
    ) -> Key<'id, TsNamedTupleMember> {
        Key::new(
            self.inner
                .ts_named_tuple_member(span, (label).raw, (element_type).raw, optional),
        )
    }
    #[inline(always)]
    pub fn ts_optional_type(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, TsOptionalType> {
        Key::new(self.inner.ts_optional_type(span, (type_annotation).raw))
    }
    #[inline(always)]
    pub fn ts_rest_type(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsTupleElement>,
    ) -> Key<'id, TsRestType> {
        Key::new(self.inner.ts_rest_type(span, (type_annotation).raw))
    }
    #[inline(always)]
    pub fn ts_js_doc_nullable_type(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
        postfix: bool,
    ) -> Key<'id, TsJsDocNullableType> {
        Key::new(
            self.inner
                .ts_js_doc_nullable_type(span, (type_annotation).raw, postfix),
        )
    }
    #[inline(always)]
    pub fn ts_js_doc_non_nullable_type(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
        postfix: bool,
    ) -> Key<'id, TsJsDocNonNullableType> {
        Key::new(
            self.inner
                .ts_js_doc_non_nullable_type(span, (type_annotation).raw, postfix),
        )
    }
    #[inline(always)]
    pub fn ts_js_doc_unknown_type(&mut self, span: Span) -> Key<'id, TsJsDocUnknownType> {
        Key::new(self.inner.ts_js_doc_unknown_type(span))
    }
    #[inline(always)]
    pub fn ts_union_type(
        &mut self,
        span: Span,
        types: Key<'id, SubRange<TsType>>,
    ) -> Key<'id, TsUnionType> {
        Key::new(self.inner.ts_union_type(span, (types).raw))
    }
    #[inline(always)]
    pub fn ts_intersection_type(
        &mut self,
        span: Span,
        types: Key<'id, SubRange<TsType>>,
    ) -> Key<'id, TsIntersectionType> {
        Key::new(self.inner.ts_intersection_type(span, (types).raw))
    }
    #[inline(always)]
    pub fn ts_conditional_type(
        &mut self,
        span: Span,
        check_type: Key<'id, TsType>,
        extends_type: Key<'id, TsType>,
        true_type: Key<'id, TsType>,
        false_type: Key<'id, TsType>,
    ) -> Key<'id, TsConditionalType> {
        Key::new(self.inner.ts_conditional_type(
            span,
            (check_type).raw,
            (extends_type).raw,
            (true_type).raw,
            (false_type).raw,
        ))
    }
    #[inline(always)]
    pub fn ts_infer_type(
        &mut self,
        span: Span,
        type_parameter: Key<'id, TsTypeParameter>,
    ) -> Key<'id, TsInferType> {
        Key::new(self.inner.ts_infer_type(span, (type_parameter).raw))
    }
    #[inline(always)]
    pub fn ts_type_operator(
        &mut self,
        span: Span,
        operator: TsTypeOperatorKind,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, TsTypeOperator> {
        Key::new(
            self.inner
                .ts_type_operator(span, operator, (type_annotation).raw),
        )
    }
    #[inline(always)]
    pub fn ts_parenthesized_type(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, TsParenthesizedType> {
        Key::new(
            self.inner
                .ts_parenthesized_type(span, (type_annotation).raw),
        )
    }
    #[inline(always)]
    pub fn ts_function_type(
        &mut self,
        span: Span,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        this_param: Option<Key<'id, TsThisParameter>>,
        params: Key<'id, FormalParameters>,
        return_type: Key<'id, TsTypeAnnotation>,
    ) -> Key<'id, TsFunctionType> {
        Key::new(self.inner.ts_function_type(
            span,
            (type_parameters).map(Key::into_raw),
            (this_param).map(Key::into_raw),
            (params).raw,
            (return_type).raw,
        ))
    }
    #[inline(always)]
    pub fn ts_constructor_type(
        &mut self,
        span: Span,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        params: Key<'id, FormalParameters>,
        return_type: Key<'id, TsTypeAnnotation>,
        r#abstract: bool,
    ) -> Key<'id, TsConstructorType> {
        Key::new(self.inner.ts_constructor_type(
            span,
            (type_parameters).map(Key::into_raw),
            (params).raw,
            (return_type).raw,
            r#abstract,
        ))
    }
    #[inline(always)]
    pub fn ts_type_predicate(
        &mut self,
        span: Span,
        parameter_name: Key<'id, TsTypePredicateName>,
        type_annotation: Option<Key<'id, TsTypeAnnotation>>,
        asserts: bool,
    ) -> Key<'id, TsTypePredicate> {
        Key::new(self.inner.ts_type_predicate(
            span,
            (parameter_name).raw,
            (type_annotation).map(Key::into_raw),
            asserts,
        ))
    }
    #[inline(always)]
    pub fn ts_type_literal(
        &mut self,
        span: Span,
        members: Key<'id, SubRange<TsTypeElement>>,
    ) -> Key<'id, TsTypeLiteral> {
        Key::new(self.inner.ts_type_literal(span, (members).raw))
    }
    #[inline(always)]
    pub fn ts_mapped_type(
        &mut self,
        span: Span,
        key: Key<'id, BindingIdentifier>,
        constraint: Key<'id, TsType>,
        name_type: Option<Key<'id, TsType>>,
        type_annotation: Option<Key<'id, TsType>>,
        optional: TsMappedTypeModifier,
        readonly: TsMappedTypeModifier,
    ) -> Key<'id, TsMappedType> {
        Key::new(self.inner.ts_mapped_type(
            span,
            (key).raw,
            (constraint).raw,
            (name_type).map(Key::into_raw),
            (type_annotation).map(Key::into_raw),
            optional,
            readonly,
        ))
    }
    #[inline(always)]
    pub fn ts_property_signature(
        &mut self,
        span: Span,
        key: Key<'id, PropertyKey>,
        type_annotation: Option<Key<'id, TsTypeAnnotation>>,
        computed: bool,
        optional: bool,
        readonly: bool,
    ) -> Key<'id, TsPropertySignature> {
        Key::new(self.inner.ts_property_signature(
            span,
            (key).raw,
            (type_annotation).map(Key::into_raw),
            computed,
            optional,
            readonly,
        ))
    }
    #[inline(always)]
    pub fn ts_method_signature(
        &mut self,
        span: Span,
        key: Key<'id, PropertyKey>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        this_param: Option<Key<'id, TsThisParameter>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        kind: TsMethodSignatureKind,
        computed: bool,
        optional: bool,
    ) -> Key<'id, TsMethodSignature> {
        Key::new(self.inner.ts_method_signature(
            span,
            (key).raw,
            (type_parameters).map(Key::into_raw),
            (this_param).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
            kind,
            computed,
            optional,
        ))
    }
    #[inline(always)]
    pub fn ts_call_signature_declaration(
        &mut self,
        span: Span,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        this_param: Option<Key<'id, TsThisParameter>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
    ) -> Key<'id, TsCallSignatureDeclaration> {
        Key::new(self.inner.ts_call_signature_declaration(
            span,
            (type_parameters).map(Key::into_raw),
            (this_param).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn ts_construct_signature_declaration(
        &mut self,
        span: Span,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
    ) -> Key<'id, TsConstructSignatureDeclaration> {
        Key::new(self.inner.ts_construct_signature_declaration(
            span,
            (type_parameters).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn ts_index_signature(
        &mut self,
        span: Span,
        parameters: Key<'id, SubRange<TsIndexSignatureParameter>>,
        type_annotation: Key<'id, TsTypeAnnotation>,
        readonly: bool,
        r#static: bool,
    ) -> Key<'id, TsIndexSignature> {
        Key::new(self.inner.ts_index_signature(
            span,
            (parameters).raw,
            (type_annotation).raw,
            readonly,
            r#static,
        ))
    }
    #[inline(always)]
    pub fn ts_type_alias_declaration(
        &mut self,
        span: Span,
        id: Key<'id, BindingIdentifier>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        type_annotation: Key<'id, TsType>,
        declare: bool,
    ) -> Key<'id, TsTypeAliasDeclaration> {
        Key::new(self.inner.ts_type_alias_declaration(
            span,
            (id).raw,
            (type_parameters).map(Key::into_raw),
            (type_annotation).raw,
            declare,
        ))
    }
    #[inline(always)]
    pub fn ts_interface_declaration(
        &mut self,
        span: Span,
        id: Key<'id, BindingIdentifier>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        extends: Key<'id, SubRange<TsInterfaceHeritage>>,
        body: Key<'id, TsInterfaceBody>,
        declare: bool,
    ) -> Key<'id, TsInterfaceDeclaration> {
        Key::new(self.inner.ts_interface_declaration(
            span,
            (id).raw,
            (type_parameters).map(Key::into_raw),
            (extends).raw,
            (body).raw,
            declare,
        ))
    }
    #[inline(always)]
    pub fn ts_interface_body(
        &mut self,
        span: Span,
        body: Key<'id, SubRange<TsTypeElement>>,
    ) -> Key<'id, TsInterfaceBody> {
        Key::new(self.inner.ts_interface_body(span, (body).raw))
    }
    #[inline(always)]
    pub fn ts_interface_heritage(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
    ) -> Key<'id, TsInterfaceHeritage> {
        Key::new(self.inner.ts_interface_heritage(
            span,
            (expression).raw,
            (type_arguments).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn ts_class_implements(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
    ) -> Key<'id, TsClassImplements> {
        Key::new(self.inner.ts_class_implements(
            span,
            (expression).raw,
            (type_arguments).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn ts_enum_declaration(
        &mut self,
        span: Span,
        id: Key<'id, BindingIdentifier>,
        body: Key<'id, TsEnumBody>,
        is_const: bool,
        declare: bool,
    ) -> Key<'id, TsEnumDeclaration> {
        Key::new(
            self.inner
                .ts_enum_declaration(span, (id).raw, (body).raw, is_const, declare),
        )
    }
    #[inline(always)]
    pub fn ts_enum_body(
        &mut self,
        span: Span,
        members: Key<'id, SubRange<TsEnumMember>>,
    ) -> Key<'id, TsEnumBody> {
        Key::new(self.inner.ts_enum_body(span, (members).raw))
    }
    #[inline(always)]
    pub fn ts_enum_member(
        &mut self,
        span: Span,
        id: Key<'id, TsEnumMemberName>,
        initializer: Option<Key<'id, Expr>>,
        computed: bool,
    ) -> Key<'id, TsEnumMember> {
        Key::new(self.inner.ts_enum_member(
            span,
            (id).raw,
            (initializer).map(Key::into_raw),
            computed,
        ))
    }
    #[inline(always)]
    pub fn ts_module_declaration(
        &mut self,
        span: Span,
        id: Key<'id, TsModuleName>,
        attributes: Option<Key<'id, TsTypeLiteral>>,
        body: Option<Key<'id, TsModuleBody>>,
        kind: TsModuleDeclarationKind,
        declare: bool,
    ) -> Key<'id, TsModuleDeclaration> {
        Key::new(self.inner.ts_module_declaration(
            span,
            (id).raw,
            (attributes).map(Key::into_raw),
            (body).map(Key::into_raw),
            kind,
            declare,
        ))
    }
    #[inline(always)]
    pub fn ts_module_block(
        &mut self,
        span: Span,
        directives: Key<'id, SubRange<Directive>>,
        body: Key<'id, SubRange<Stmt>>,
    ) -> Key<'id, TsModuleBlock> {
        Key::new(
            self.inner
                .ts_module_block(span, (directives).raw, (body).raw),
        )
    }
    #[inline(always)]
    pub fn ts_global_declaration(
        &mut self,
        span: Span,
        id: Key<'id, IdentifierName>,
        body: Key<'id, TsModuleBlock>,
        declare: bool,
    ) -> Key<'id, TsGlobalDeclaration> {
        Key::new(
            self.inner
                .ts_global_declaration(span, (id).raw, (body).raw, declare),
        )
    }
    #[inline(always)]
    pub fn ts_parameter_property(
        &mut self,
        span: Span,
        decorators: Key<'id, SubRange<Decorator>>,
        parameter: Key<'id, FormalParameter>,
        r#override: bool,
        readonly: bool,
        accessibility: Accessibility,
    ) -> Key<'id, TsParameterProperty> {
        Key::new(self.inner.ts_parameter_property(
            span,
            (decorators).raw,
            (parameter).raw,
            r#override,
            readonly,
            accessibility,
        ))
    }
    #[inline(always)]
    pub fn ts_this_parameter(
        &mut self,
        span: Span,
        type_annotation: Option<Key<'id, TsTypeAnnotation>>,
    ) -> Key<'id, TsThisParameter> {
        Key::new(
            self.inner
                .ts_this_parameter(span, (type_annotation).map(Key::into_raw)),
        )
    }
    #[inline(always)]
    pub fn ts_as_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, TsAsExpression> {
        Key::new(
            self.inner
                .ts_as_expression(span, (expression).raw, (type_annotation).raw),
        )
    }
    #[inline(always)]
    pub fn ts_satisfies_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, TsSatisfiesExpression> {
        Key::new(
            self.inner
                .ts_satisfies_expression(span, (expression).raw, (type_annotation).raw),
        )
    }
    #[inline(always)]
    pub fn ts_type_assertion(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
        expression: Key<'id, Expr>,
    ) -> Key<'id, TsTypeAssertion> {
        Key::new(
            self.inner
                .ts_type_assertion(span, (type_annotation).raw, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn ts_non_null_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, TsNonNullExpression> {
        Key::new(self.inner.ts_non_null_expression(span, (expression).raw))
    }
    #[inline(always)]
    pub fn ts_instantiation_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_arguments: Key<'id, TsTypeParameterInstantiation>,
    ) -> Key<'id, TsInstantiationExpression> {
        Key::new(self.inner.ts_instantiation_expression(
            span,
            (expression).raw,
            (type_arguments).raw,
        ))
    }
    #[inline(always)]
    pub fn ts_export_assignment(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, TsExportAssignment> {
        Key::new(self.inner.ts_export_assignment(span, (expression).raw))
    }
    #[inline(always)]
    pub fn ts_namespace_export_declaration(
        &mut self,
        span: Span,
        id: Key<'id, IdentifierName>,
    ) -> Key<'id, TsNamespaceExportDeclaration> {
        Key::new(self.inner.ts_namespace_export_declaration(span, (id).raw))
    }
    #[inline(always)]
    pub fn ts_import_equals_declaration(
        &mut self,
        span: Span,
        id: Key<'id, BindingIdentifier>,
        module_reference: Key<'id, TsModuleReference>,
        import_kind: ImportOrExportKind,
    ) -> Key<'id, TsImportEqualsDeclaration> {
        Key::new(self.inner.ts_import_equals_declaration(
            span,
            (id).raw,
            (module_reference).raw,
            import_kind,
        ))
    }
    #[inline(always)]
    pub fn ts_external_module_reference(
        &mut self,
        span: Span,
        expression: Key<'id, StringLiteral>,
    ) -> Key<'id, TsExternalModuleReference> {
        Key::new(
            self.inner
                .ts_external_module_reference(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn ts_index_signature_parameter(
        &mut self,
        span: Span,
        name: Key<'id, BindingIdentifier>,
        type_annotation: Key<'id, TsTypeAnnotation>,
    ) -> Key<'id, TsIndexSignatureParameter> {
        Key::new(
            self.inner
                .ts_index_signature_parameter(span, (name).raw, (type_annotation).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_element_name_jsx_identifier(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, JsxElementName> {
        Key::new(self.inner.jsx_element_name_jsx_identifier(span, (name).raw))
    }
    #[inline(always)]
    pub fn jsx_element_name_jsx_namespaced_name(
        &mut self,
        span: Span,
        namespace: Key<'id, JsxIdentifier>,
        name: Key<'id, JsxIdentifier>,
    ) -> Key<'id, JsxElementName> {
        Key::new(
            self.inner
                .jsx_element_name_jsx_namespaced_name(span, (namespace).raw, (name).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_element_name_jsx_member_expression(
        &mut self,
        span: Span,
        object: Key<'id, JsxMemberExpressionObject>,
        property: Key<'id, JsxIdentifier>,
    ) -> Key<'id, JsxElementName> {
        Key::new(self.inner.jsx_element_name_jsx_member_expression(
            span,
            (object).raw,
            (property).raw,
        ))
    }
    #[inline(always)]
    pub fn jsx_member_expression_object_jsx_identifier(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, JsxMemberExpressionObject> {
        Key::new(
            self.inner
                .jsx_member_expression_object_jsx_identifier(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_member_expression_object_jsx_member_expression(
        &mut self,
        span: Span,
        object: Key<'id, JsxMemberExpressionObject>,
        property: Key<'id, JsxIdentifier>,
    ) -> Key<'id, JsxMemberExpressionObject> {
        Key::new(
            self.inner
                .jsx_member_expression_object_jsx_member_expression(
                    span,
                    (object).raw,
                    (property).raw,
                ),
        )
    }
    #[inline(always)]
    pub fn jsx_attribute_name_jsx_identifier(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, JsxAttributeName> {
        Key::new(
            self.inner
                .jsx_attribute_name_jsx_identifier(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_attribute_name_jsx_namespaced_name(
        &mut self,
        span: Span,
        namespace: Key<'id, JsxIdentifier>,
        name: Key<'id, JsxIdentifier>,
    ) -> Key<'id, JsxAttributeName> {
        Key::new(self.inner.jsx_attribute_name_jsx_namespaced_name(
            span,
            (namespace).raw,
            (name).raw,
        ))
    }
    #[inline(always)]
    pub fn jsx_attribute_item_jsx_attribute(
        &mut self,
        span: Span,
        name: Key<'id, JsxAttributeName>,
        value: Option<Key<'id, JsxAttributeValue>>,
    ) -> Key<'id, JsxAttributeItem> {
        Key::new(self.inner.jsx_attribute_item_jsx_attribute(
            span,
            (name).raw,
            (value).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn jsx_attribute_item_jsx_spread_attribute(
        &mut self,
        span: Span,
        argument: Key<'id, Expr>,
    ) -> Key<'id, JsxAttributeItem> {
        Key::new(
            self.inner
                .jsx_attribute_item_jsx_spread_attribute(span, (argument).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_attribute_value_string_literal(
        &mut self,
        span: Span,
        value: Key<'id, AstWtf8>,
        raw: Key<'id, AstUtf8>,
    ) -> Key<'id, JsxAttributeValue> {
        Key::new(
            self.inner
                .jsx_attribute_value_string_literal(span, (value).raw, (raw).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_attribute_value_jsx_expression_container(
        &mut self,
        span: Span,
        expression: Key<'id, JsxExpression>,
    ) -> Key<'id, JsxAttributeValue> {
        Key::new(
            self.inner
                .jsx_attribute_value_jsx_expression_container(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_attribute_value_jsx_element(
        &mut self,
        span: Span,
        opening_element: Key<'id, JsxOpeningElement>,
        children: Key<'id, SubRange<JsxChild>>,
        closing_element: Option<Key<'id, JsxClosingElement>>,
    ) -> Key<'id, JsxAttributeValue> {
        Key::new(self.inner.jsx_attribute_value_jsx_element(
            span,
            (opening_element).raw,
            (children).raw,
            (closing_element).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn jsx_attribute_value_jsx_fragment(
        &mut self,
        span: Span,
        opening_fragment: Key<'id, JsxOpeningFragment>,
        children: Key<'id, SubRange<JsxChild>>,
        closing_fragment: Key<'id, JsxClosingFragment>,
    ) -> Key<'id, JsxAttributeValue> {
        Key::new(self.inner.jsx_attribute_value_jsx_fragment(
            span,
            (opening_fragment).raw,
            (children).raw,
            (closing_fragment).raw,
        ))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_identifier_reference(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, JsxExpression> {
        Key::new(
            self.inner
                .jsx_expression_expr_identifier_reference(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_expression_expr_this_expression(&mut self, span: Span) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_this_expression(span))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_super(&mut self, span: Span) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_super(span))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_meta_property(
        &mut self,
        span: Span,
        meta: Key<'id, IdentifierName>,
        property: Key<'id, IdentifierName>,
    ) -> Key<'id, JsxExpression> {
        Key::new(
            self.inner
                .jsx_expression_expr_meta_property(span, (meta).raw, (property).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_expression_expr_string_literal(
        &mut self,
        span: Span,
        value: Key<'id, AstWtf8>,
        raw: Key<'id, AstUtf8>,
    ) -> Key<'id, JsxExpression> {
        Key::new(
            self.inner
                .jsx_expression_expr_string_literal(span, (value).raw, (raw).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_expression_expr_numeric_literal(
        &mut self,
        span: Span,
        value: f64,
        raw: Option<Key<'id, AstUtf8>>,
    ) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_numeric_literal(
            span,
            value,
            (raw).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_big_int_literal(
        &mut self,
        span: Span,
        raw: Key<'id, AstUtf8>,
    ) -> Key<'id, JsxExpression> {
        Key::new(
            self.inner
                .jsx_expression_expr_big_int_literal(span, (raw).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_expression_expr_boolean_literal(
        &mut self,
        span: Span,
        value: bool,
    ) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_boolean_literal(span, value))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_null_literal(&mut self, span: Span) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_null_literal(span))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_reg_exp_literal(
        &mut self,
        span: Span,
        pattern: Key<'id, AstUtf8>,
        flags: Key<'id, AstUtf8>,
    ) -> Key<'id, JsxExpression> {
        Key::new(
            self.inner
                .jsx_expression_expr_reg_exp_literal(span, (pattern).raw, (flags).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_expression_expr_template_literal(
        &mut self,
        span: Span,
        quasis: Key<'id, SubRange<TemplateElement>>,
        expressions: Key<'id, SubRange<Expr>>,
    ) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_template_literal(
            span,
            (quasis).raw,
            (expressions).raw,
        ))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_binary_expression(
        &mut self,
        span: Span,
        left: Key<'id, Expr>,
        right: Key<'id, Expr>,
        operator: BinaryOperator,
    ) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_binary_expression(
            span,
            (left).raw,
            (right).raw,
            operator,
        ))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_logical_expression(
        &mut self,
        span: Span,
        left: Key<'id, Expr>,
        right: Key<'id, Expr>,
        operator: LogicalOperator,
    ) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_logical_expression(
            span,
            (left).raw,
            (right).raw,
            operator,
        ))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_unary_expression(
        &mut self,
        span: Span,
        argument: Key<'id, Expr>,
        operator: UnaryOperator,
    ) -> Key<'id, JsxExpression> {
        Key::new(
            self.inner
                .jsx_expression_expr_unary_expression(span, (argument).raw, operator),
        )
    }
    #[inline(always)]
    pub fn jsx_expression_expr_update_expression(
        &mut self,
        span: Span,
        argument: Key<'id, SimpleAssignmentTarget>,
        operator: UpdateOperator,
        prefix: bool,
    ) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_update_expression(
            span,
            (argument).raw,
            operator,
            prefix,
        ))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_assignment_expression(
        &mut self,
        span: Span,
        left: Key<'id, AssignmentTarget>,
        right: Key<'id, Expr>,
        operator: AssignmentOperator,
    ) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_assignment_expression(
            span,
            (left).raw,
            (right).raw,
            operator,
        ))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_conditional_expression(
        &mut self,
        span: Span,
        test: Key<'id, Expr>,
        consequent: Key<'id, Expr>,
        alternate: Key<'id, Expr>,
    ) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_conditional_expression(
            span,
            (test).raw,
            (consequent).raw,
            (alternate).raw,
        ))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_sequence_expression(
        &mut self,
        span: Span,
        expressions: Key<'id, SubRange<Expr>>,
    ) -> Key<'id, JsxExpression> {
        Key::new(
            self.inner
                .jsx_expression_expr_sequence_expression(span, (expressions).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_expression_expr_member_expression(
        &mut self,
        span: Span,
        object: Key<'id, Expr>,
        property: Key<'id, PropertyKey>,
        computed: bool,
        optional: bool,
    ) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_member_expression(
            span,
            (object).raw,
            (property).raw,
            computed,
            optional,
        ))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_call_expression(
        &mut self,
        span: Span,
        callee: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        arguments: Key<'id, SubRange<Argument>>,
        optional: bool,
        pure: bool,
    ) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_call_expression(
            span,
            (callee).raw,
            (type_arguments).map(Key::into_raw),
            (arguments).raw,
            optional,
            pure,
        ))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_chain_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, JsxExpression> {
        Key::new(
            self.inner
                .jsx_expression_expr_chain_expression(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_expression_expr_new_expression(
        &mut self,
        span: Span,
        callee: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        arguments: Key<'id, SubRange<Argument>>,
    ) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_new_expression(
            span,
            (callee).raw,
            (type_arguments).map(Key::into_raw),
            (arguments).raw,
        ))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_tagged_template_expression(
        &mut self,
        span: Span,
        tag: Key<'id, Expr>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        quasi: Key<'id, TemplateLiteral>,
    ) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_tagged_template_expression(
            span,
            (tag).raw,
            (type_arguments).map(Key::into_raw),
            (quasi).raw,
        ))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_arrow_function_expression(
        &mut self,
        span: Span,
        expression: bool,
        r#async: bool,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        body: Key<'id, ArrowFunctionBody>,
    ) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_arrow_function_expression(
            span,
            expression,
            r#async,
            (type_parameters).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
            (body).raw,
        ))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_array_expression(
        &mut self,
        span: Span,
        elements: Key<'id, SubRange<Option<Argument>>>,
    ) -> Key<'id, JsxExpression> {
        Key::new(
            self.inner
                .jsx_expression_expr_array_expression(span, (elements).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_expression_expr_object_expression(
        &mut self,
        span: Span,
        properties: Key<'id, SubRange<ObjectPropertyKind>>,
    ) -> Key<'id, JsxExpression> {
        Key::new(
            self.inner
                .jsx_expression_expr_object_expression(span, (properties).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_expression_expr_parenthesized_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, JsxExpression> {
        Key::new(
            self.inner
                .jsx_expression_expr_parenthesized_expression(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_expression_expr_function(
        &mut self,
        span: Span,
        function_type: FunctionType,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        this_param: Option<Key<'id, TsThisParameter>>,
        params: Key<'id, FormalParameters>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
        body: Key<'id, FunctionBody>,
        generator: bool,
        r#async: bool,
    ) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_function(
            span,
            function_type,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (this_param).map(Key::into_raw),
            (params).raw,
            (return_type).map(Key::into_raw),
            (body).raw,
            generator,
            r#async,
        ))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_class(
        &mut self,
        span: Span,
        class_type: ClassType,
        decorators: Key<'id, SubRange<Decorator>>,
        id: Option<Key<'id, BindingIdentifier>>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
        super_class: Option<Key<'id, Expr>>,
        super_type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        implements: Key<'id, SubRange<TsClassImplements>>,
        body: Key<'id, ClassBody>,
        r#abstract: bool,
        declare: bool,
    ) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_class(
            span,
            class_type,
            (decorators).raw,
            (id).map(Key::into_raw),
            (type_parameters).map(Key::into_raw),
            (super_class).map(Key::into_raw),
            (super_type_arguments).map(Key::into_raw),
            (implements).raw,
            (body).raw,
            r#abstract,
            declare,
        ))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_import_expression(
        &mut self,
        span: Span,
        source: Key<'id, Expr>,
        options: Option<Key<'id, Expr>>,
        phase: Option<ImportPhase>,
        sync: bool,
    ) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_import_expression(
            span,
            (source).raw,
            (options).map(Key::into_raw),
            phase,
            sync,
        ))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_await_expression(
        &mut self,
        span: Span,
        argument: Key<'id, Expr>,
    ) -> Key<'id, JsxExpression> {
        Key::new(
            self.inner
                .jsx_expression_expr_await_expression(span, (argument).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_expression_expr_yield_expression(
        &mut self,
        span: Span,
        argument: Option<Key<'id, Expr>>,
        delegate: bool,
    ) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_yield_expression(
            span,
            (argument).map(Key::into_raw),
            delegate,
        ))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_private_identifier(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, JsxExpression> {
        Key::new(
            self.inner
                .jsx_expression_expr_private_identifier(span, (name).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_expression_expr_ts_as_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_ts_as_expression(
            span,
            (expression).raw,
            (type_annotation).raw,
        ))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_ts_satisfies_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_annotation: Key<'id, TsType>,
    ) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_ts_satisfies_expression(
            span,
            (expression).raw,
            (type_annotation).raw,
        ))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_ts_type_assertion(
        &mut self,
        span: Span,
        type_annotation: Key<'id, TsType>,
        expression: Key<'id, Expr>,
    ) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_ts_type_assertion(
            span,
            (type_annotation).raw,
            (expression).raw,
        ))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_ts_non_null_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, JsxExpression> {
        Key::new(
            self.inner
                .jsx_expression_expr_ts_non_null_expression(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_expression_expr_ts_instantiation_expression(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
        type_arguments: Key<'id, TsTypeParameterInstantiation>,
    ) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_ts_instantiation_expression(
            span,
            (expression).raw,
            (type_arguments).raw,
        ))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_jsx_element(
        &mut self,
        span: Span,
        opening_element: Key<'id, JsxOpeningElement>,
        children: Key<'id, SubRange<JsxChild>>,
        closing_element: Option<Key<'id, JsxClosingElement>>,
    ) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_jsx_element(
            span,
            (opening_element).raw,
            (children).raw,
            (closing_element).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn jsx_expression_expr_jsx_fragment(
        &mut self,
        span: Span,
        opening_fragment: Key<'id, JsxOpeningFragment>,
        children: Key<'id, SubRange<JsxChild>>,
        closing_fragment: Key<'id, JsxClosingFragment>,
    ) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_expr_jsx_fragment(
            span,
            (opening_fragment).raw,
            (children).raw,
            (closing_fragment).raw,
        ))
    }
    #[inline(always)]
    pub fn jsx_expression_jsx_empty_expression(&mut self, span: Span) -> Key<'id, JsxExpression> {
        Key::new(self.inner.jsx_expression_jsx_empty_expression(span))
    }
    #[inline(always)]
    pub fn jsx_child_jsx_text(
        &mut self,
        span: Span,
        value: Key<'id, AstUtf8>,
    ) -> Key<'id, JsxChild> {
        Key::new(self.inner.jsx_child_jsx_text(span, (value).raw))
    }
    #[inline(always)]
    pub fn jsx_child_jsx_expression_container(
        &mut self,
        span: Span,
        expression: Key<'id, JsxExpression>,
    ) -> Key<'id, JsxChild> {
        Key::new(
            self.inner
                .jsx_child_jsx_expression_container(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_child_jsx_spread_child(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, JsxChild> {
        Key::new(
            self.inner
                .jsx_child_jsx_spread_child(span, (expression).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_child_jsx_element(
        &mut self,
        span: Span,
        opening_element: Key<'id, JsxOpeningElement>,
        children: Key<'id, SubRange<JsxChild>>,
        closing_element: Option<Key<'id, JsxClosingElement>>,
    ) -> Key<'id, JsxChild> {
        Key::new(self.inner.jsx_child_jsx_element(
            span,
            (opening_element).raw,
            (children).raw,
            (closing_element).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn jsx_child_jsx_fragment(
        &mut self,
        span: Span,
        opening_fragment: Key<'id, JsxOpeningFragment>,
        children: Key<'id, SubRange<JsxChild>>,
        closing_fragment: Key<'id, JsxClosingFragment>,
    ) -> Key<'id, JsxChild> {
        Key::new(self.inner.jsx_child_jsx_fragment(
            span,
            (opening_fragment).raw,
            (children).raw,
            (closing_fragment).raw,
        ))
    }
    #[inline(always)]
    pub fn jsx_element(
        &mut self,
        span: Span,
        opening_element: Key<'id, JsxOpeningElement>,
        children: Key<'id, SubRange<JsxChild>>,
        closing_element: Option<Key<'id, JsxClosingElement>>,
    ) -> Key<'id, JsxElement> {
        Key::new(self.inner.jsx_element(
            span,
            (opening_element).raw,
            (children).raw,
            (closing_element).map(Key::into_raw),
        ))
    }
    #[inline(always)]
    pub fn jsx_opening_element(
        &mut self,
        span: Span,
        name: Key<'id, JsxElementName>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
        attributes: Key<'id, SubRange<JsxAttributeItem>>,
        self_closing: bool,
    ) -> Key<'id, JsxOpeningElement> {
        Key::new(self.inner.jsx_opening_element(
            span,
            (name).raw,
            (type_arguments).map(Key::into_raw),
            (attributes).raw,
            self_closing,
        ))
    }
    #[inline(always)]
    pub fn jsx_closing_element(
        &mut self,
        span: Span,
        name: Key<'id, JsxElementName>,
    ) -> Key<'id, JsxClosingElement> {
        Key::new(self.inner.jsx_closing_element(span, (name).raw))
    }
    #[inline(always)]
    pub fn jsx_fragment(
        &mut self,
        span: Span,
        opening_fragment: Key<'id, JsxOpeningFragment>,
        children: Key<'id, SubRange<JsxChild>>,
        closing_fragment: Key<'id, JsxClosingFragment>,
    ) -> Key<'id, JsxFragment> {
        Key::new(self.inner.jsx_fragment(
            span,
            (opening_fragment).raw,
            (children).raw,
            (closing_fragment).raw,
        ))
    }
    #[inline(always)]
    pub fn jsx_opening_fragment(&mut self, span: Span) -> Key<'id, JsxOpeningFragment> {
        Key::new(self.inner.jsx_opening_fragment(span))
    }
    #[inline(always)]
    pub fn jsx_closing_fragment(&mut self, span: Span) -> Key<'id, JsxClosingFragment> {
        Key::new(self.inner.jsx_closing_fragment(span))
    }
    #[inline(always)]
    pub fn jsx_identifier(
        &mut self,
        span: Span,
        name: Key<'id, AstUtf8>,
    ) -> Key<'id, JsxIdentifier> {
        Key::new(self.inner.jsx_identifier(span, (name).raw))
    }
    #[inline(always)]
    pub fn jsx_namespaced_name(
        &mut self,
        span: Span,
        namespace: Key<'id, JsxIdentifier>,
        name: Key<'id, JsxIdentifier>,
    ) -> Key<'id, JsxNamespacedName> {
        Key::new(
            self.inner
                .jsx_namespaced_name(span, (namespace).raw, (name).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_member_expression(
        &mut self,
        span: Span,
        object: Key<'id, JsxMemberExpressionObject>,
        property: Key<'id, JsxIdentifier>,
    ) -> Key<'id, JsxMemberExpression> {
        Key::new(
            self.inner
                .jsx_member_expression(span, (object).raw, (property).raw),
        )
    }
    #[inline(always)]
    pub fn jsx_attribute(
        &mut self,
        span: Span,
        name: Key<'id, JsxAttributeName>,
        value: Option<Key<'id, JsxAttributeValue>>,
    ) -> Key<'id, JsxAttribute> {
        Key::new(
            self.inner
                .jsx_attribute(span, (name).raw, (value).map(Key::into_raw)),
        )
    }
    #[inline(always)]
    pub fn jsx_spread_attribute(
        &mut self,
        span: Span,
        argument: Key<'id, Expr>,
    ) -> Key<'id, JsxSpreadAttribute> {
        Key::new(self.inner.jsx_spread_attribute(span, (argument).raw))
    }
    #[inline(always)]
    pub fn jsx_expression_container(
        &mut self,
        span: Span,
        expression: Key<'id, JsxExpression>,
    ) -> Key<'id, JsxExpressionContainer> {
        Key::new(self.inner.jsx_expression_container(span, (expression).raw))
    }
    #[inline(always)]
    pub fn jsx_empty_expression(&mut self, span: Span) -> Key<'id, JsxEmptyExpression> {
        Key::new(self.inner.jsx_empty_expression(span))
    }
    #[inline(always)]
    pub fn jsx_text(&mut self, span: Span, value: Key<'id, AstUtf8>) -> Key<'id, JsxText> {
        Key::new(self.inner.jsx_text(span, (value).raw))
    }
    #[inline(always)]
    pub fn jsx_spread_child(
        &mut self,
        span: Span,
        expression: Key<'id, Expr>,
    ) -> Key<'id, JsxSpreadChild> {
        Key::new(self.inner.jsx_spread_child(span, (expression).raw))
    }
}
