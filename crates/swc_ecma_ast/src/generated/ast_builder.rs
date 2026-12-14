#![allow(
    unused,
    clippy::useless_conversion,
    clippy::identity_op,
    clippy::too_many_arguments
)]
use crate::*;
#[cfg(not(all(target_arch = "wasm32", feature = "wasm_plugin")))]
mod native {
    use crate::native::ast_payload::*;
    use crate::*;
    use swc_next_allocator::Idx;
    impl<'a, B> Ast<'a, B> {
        #[inline]
        pub fn program(
            &mut self,
            span: Span,
            directives: SubRange<Directive<B>>,
            body: SubRange<Stmt<B>>,
            hashbang: Option<Hashbang<B>>,
        ) -> Program<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    sub_range: (directives).rebrand(),
                })
                .units
            };
            let _extra_field1 = unsafe {
                (ExtraData {
                    sub_range: (body).rebrand(),
                })
                .units
            };
            let _extra_data = [
                _extra_field0[0],
                _extra_field0[1],
                _extra_field1[0],
                _extra_field1[1],
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            Program(self.add_node(
                span,
                NodeKind::Program,
                0,
                NodePayload {
                    program: ProgramPayload {
                        hashbang: hashbang.map_or(u32::MAX, |node| node.node_id().index() as u32),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn super_(&mut self, span: Span) -> Super<B> {
            Super(self.add_node(span, NodeKind::Super, 0, NodePayload { raw: [0; 8] }))
        }
        #[inline]
        pub fn this_expression(&mut self, span: Span) -> ThisExpression<B> {
            ThisExpression(self.add_node(
                span,
                NodeKind::ThisExpression,
                0,
                NodePayload { raw: [0; 8] },
            ))
        }
        #[inline]
        pub fn string_literal(
            &mut self,
            span: Span,
            value: AstWtf8<B>,
            raw: AstUtf8<B>,
        ) -> StringLiteral<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    wtf8: (value).rebrand(),
                })
                .units
            };
            let _extra_field1 = unsafe {
                (ExtraData {
                    utf8: (raw).rebrand(),
                })
                .units
            };
            let _extra_data = [
                _extra_field0[0],
                _extra_field0[1],
                _extra_field1[0],
                _extra_field1[1],
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            StringLiteral(self.add_node(
                span,
                NodeKind::StringLiteral,
                0,
                NodePayload {
                    string_literal: StringLiteralPayload {
                        _pad0: [0; 4usize],
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn numeric_literal(
            &mut self,
            span: Span,
            value: f64,
            raw: Option<AstUtf8<B>>,
        ) -> NumericLiteral<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    units: {
                        let bits = (value).to_bits();
                        [
                            ExtraDataUnit { word: bits as u32 },
                            ExtraDataUnit {
                                word: (bits >> 32) as u32,
                            },
                        ]
                    },
                })
                .units
            };
            let _extra_field1 = unsafe {
                (ExtraData {
                    utf8: (raw).map_or(crate::AstUtf8::new(u32::MAX, 0), AstUtf8::rebrand),
                })
                .units
            };
            let _extra_data = [
                _extra_field0[0],
                _extra_field0[1],
                _extra_field1[0],
                _extra_field1[1],
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            NumericLiteral(self.add_node(
                span,
                NodeKind::NumericLiteral,
                0,
                NodePayload {
                    numeric_literal: NumericLiteralPayload {
                        _pad0: [0; 4usize],
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn big_int_literal(&mut self, span: Span, raw: AstUtf8<B>) -> BigIntLiteral<B> {
            BigIntLiteral(self.add_node(
                span,
                NodeKind::BigIntLiteral,
                0,
                NodePayload {
                    big_int_literal: BigIntLiteralPayload {
                        raw: (raw).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn boolean_literal(&mut self, span: Span, value: bool) -> BooleanLiteral<B> {
            BooleanLiteral(self.add_node(
                span,
                NodeKind::BooleanLiteral,
                (value as u8),
                NodePayload {
                    boolean_literal: BooleanLiteralPayload { _pad0: [0; 8usize] },
                },
            ))
        }
        #[inline]
        pub fn null_literal(&mut self, span: Span) -> NullLiteral<B> {
            NullLiteral(self.add_node(span, NodeKind::NullLiteral, 0, NodePayload { raw: [0; 8] }))
        }
        #[inline]
        pub fn reg_exp_literal(
            &mut self,
            span: Span,
            pattern: AstUtf8<B>,
            flags: AstUtf8<B>,
        ) -> RegExpLiteral<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    utf8: (pattern).rebrand(),
                })
                .units
            };
            let _extra_field1 = unsafe {
                (ExtraData {
                    utf8: (flags).rebrand(),
                })
                .units
            };
            let _extra_data = [
                _extra_field0[0],
                _extra_field0[1],
                _extra_field1[0],
                _extra_field1[1],
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            RegExpLiteral(self.add_node(
                span,
                NodeKind::RegExpLiteral,
                0,
                NodePayload {
                    reg_exp_literal: RegExpLiteralPayload {
                        _pad0: [0; 4usize],
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn template_literal(
            &mut self,
            span: Span,
            quasis: SubRange<TemplateElement<B>>,
            expressions: SubRange<Expr<B>>,
        ) -> TemplateLiteral<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    sub_range: (quasis).rebrand(),
                })
                .units
            };
            let _extra_field1 = unsafe {
                (ExtraData {
                    sub_range: (expressions).rebrand(),
                })
                .units
            };
            let _extra_data = [
                _extra_field0[0],
                _extra_field0[1],
                _extra_field1[0],
                _extra_field1[1],
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            TemplateLiteral(self.add_node(
                span,
                NodeKind::TemplateLiteral,
                0,
                NodePayload {
                    template_literal: TemplateLiteralPayload {
                        _pad0: [0; 4usize],
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn template_element(
            &mut self,
            span: Span,
            cooked: AstWtf8<B>,
            raw: AstUtf8<B>,
            tail: bool,
            is_cooked_undefined: bool,
        ) -> TemplateElement<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    wtf8: (cooked).rebrand(),
                })
                .units
            };
            let _extra_field1 = unsafe {
                (ExtraData {
                    utf8: (raw).rebrand(),
                })
                .units
            };
            let _extra_data = [
                _extra_field0[0],
                _extra_field0[1],
                _extra_field1[0],
                _extra_field1[1],
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            TemplateElement(self.add_node(
                span,
                NodeKind::TemplateElement,
                (tail as u8) | ((is_cooked_undefined as u8) << 1u8),
                NodePayload {
                    template_element: TemplateElementPayload {
                        _pad0: [0; 4usize],
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn identifier_reference(
            &mut self,
            span: Span,
            name: AstUtf8<B>,
        ) -> IdentifierReference<B> {
            IdentifierReference(self.add_node(
                span,
                NodeKind::IdentifierReference,
                0,
                NodePayload {
                    identifier_reference: IdentifierReferencePayload {
                        name: (name).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn private_identifier(&mut self, span: Span, name: AstUtf8<B>) -> PrivateIdentifier<B> {
            PrivateIdentifier(self.add_node(
                span,
                NodeKind::PrivateIdentifier,
                0,
                NodePayload {
                    private_identifier: PrivateIdentifierPayload {
                        name: (name).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn binding_identifier(&mut self, span: Span, name: AstUtf8<B>) -> BindingIdentifier<B> {
            BindingIdentifier(self.add_node(
                span,
                NodeKind::BindingIdentifier,
                0,
                NodePayload {
                    binding_identifier: BindingIdentifierPayload {
                        name: (name).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn identifier_name(&mut self, span: Span, name: AstUtf8<B>) -> IdentifierName<B> {
            IdentifierName(self.add_node(
                span,
                NodeKind::IdentifierName,
                0,
                NodePayload {
                    identifier_name: IdentifierNamePayload {
                        name: (name).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn label_identifier(&mut self, span: Span, name: AstUtf8<B>) -> LabelIdentifier<B> {
            LabelIdentifier(self.add_node(
                span,
                NodeKind::LabelIdentifier,
                0,
                NodePayload {
                    label_identifier: LabelIdentifierPayload {
                        name: (name).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn assignment_pattern(
            &mut self,
            span: Span,
            left: BindingPattern<B>,
            right: Expr<B>,
        ) -> AssignmentPattern<B> {
            AssignmentPattern(self.add_node(
                span,
                NodeKind::AssignmentPattern,
                0,
                NodePayload {
                    assignment_pattern: AssignmentPatternPayload {
                        left: BindingPattern((left).0.into_raw()),
                        right: Expr((right).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn binding_rest_element(
            &mut self,
            span: Span,
            argument: BindingPattern<B>,
        ) -> BindingRestElement<B> {
            BindingRestElement(self.add_node(
                span,
                NodeKind::BindingRestElement,
                0,
                NodePayload {
                    binding_rest_element: BindingRestElementPayload {
                        argument: BindingPattern((argument).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn array_pattern(
            &mut self,
            span: Span,
            elements: SubRange<Option<BindingPattern<B>>>,
            rest: Option<BindingRestElement<B>>,
        ) -> ArrayPattern<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    sub_range: (elements).rebrand(),
                })
                .units
            };
            let _extra_data = [_extra_field0[0], _extra_field0[1]];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            ArrayPattern(self.add_node(
                span,
                NodeKind::ArrayPattern,
                0,
                NodePayload {
                    array_pattern: ArrayPatternPayload {
                        rest: rest.map_or(u32::MAX, |node| node.node_id().index() as u32),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn object_pattern(
            &mut self,
            span: Span,
            properties: SubRange<BindingProperty<B>>,
            rest: Option<BindingRestElement<B>>,
        ) -> ObjectPattern<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    sub_range: (properties).rebrand(),
                })
                .units
            };
            let _extra_data = [_extra_field0[0], _extra_field0[1]];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            ObjectPattern(self.add_node(
                span,
                NodeKind::ObjectPattern,
                0,
                NodePayload {
                    object_pattern: ObjectPatternPayload {
                        rest: rest.map_or(u32::MAX, |node| node.node_id().index() as u32),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn binding_property(
            &mut self,
            span: Span,
            key: PropertyKey<B>,
            value: BindingPattern<B>,
            shorthand: bool,
            computed: bool,
        ) -> BindingProperty<B> {
            BindingProperty(self.add_node(
                span,
                NodeKind::BindingProperty,
                (shorthand as u8) | ((computed as u8) << 1u8),
                NodePayload {
                    binding_property: BindingPropertyPayload {
                        key: PropertyKey((key).0.into_raw()),
                        value: BindingPattern((value).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn binary_expression(
            &mut self,
            span: Span,
            left: Expr<B>,
            right: Expr<B>,
            operator: BinaryOperator,
        ) -> BinaryExpression<B> {
            BinaryExpression(self.add_node(
                span,
                NodeKind::BinaryExpression,
                (operator as u8),
                NodePayload {
                    binary_expression: BinaryExpressionPayload {
                        left: Expr((left).0.into_raw()),
                        right: Expr((right).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn logical_expression(
            &mut self,
            span: Span,
            left: Expr<B>,
            right: Expr<B>,
            operator: LogicalOperator,
        ) -> LogicalExpression<B> {
            LogicalExpression(self.add_node(
                span,
                NodeKind::LogicalExpression,
                (operator as u8),
                NodePayload {
                    logical_expression: LogicalExpressionPayload {
                        left: Expr((left).0.into_raw()),
                        right: Expr((right).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn conditional_expression(
            &mut self,
            span: Span,
            test: Expr<B>,
            consequent: Expr<B>,
            alternate: Expr<B>,
        ) -> ConditionalExpression<B> {
            let _extra_data = [
                ExtraDataUnit {
                    node_id: (consequent).node_id().into_raw(),
                },
                ExtraDataUnit {
                    node_id: (alternate).node_id().into_raw(),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            ConditionalExpression(self.add_node(
                span,
                NodeKind::ConditionalExpression,
                0,
                NodePayload {
                    conditional_expression: ConditionalExpressionPayload {
                        test: Expr((test).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn unary_expression(
            &mut self,
            span: Span,
            argument: Expr<B>,
            operator: UnaryOperator,
        ) -> UnaryExpression<B> {
            UnaryExpression(self.add_node(
                span,
                NodeKind::UnaryExpression,
                (operator as u8),
                NodePayload {
                    unary_expression: UnaryExpressionPayload {
                        argument: Expr((argument).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn update_expression(
            &mut self,
            span: Span,
            argument: SimpleAssignmentTarget<B>,
            operator: UpdateOperator,
            prefix: bool,
        ) -> UpdateExpression<B> {
            UpdateExpression(self.add_node(
                span,
                NodeKind::UpdateExpression,
                (operator as u8) | ((prefix as u8) << 1u8),
                NodePayload {
                    update_expression: UpdateExpressionPayload {
                        argument: SimpleAssignmentTarget((argument).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn assignment_expression(
            &mut self,
            span: Span,
            left: AssignmentTarget<B>,
            right: Expr<B>,
            operator: AssignmentOperator,
        ) -> AssignmentExpression<B> {
            AssignmentExpression(self.add_node(
                span,
                NodeKind::AssignmentExpression,
                (operator as u8),
                NodePayload {
                    assignment_expression: AssignmentExpressionPayload {
                        left: AssignmentTarget((left).0.into_raw()),
                        right: Expr((right).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn variable_declaration(
            &mut self,
            span: Span,
            kind: VariableKind,
            declarators: SubRange<VariableDeclarator<B>>,
            declare: bool,
        ) -> VariableDeclaration<B> {
            VariableDeclaration(self.add_node(
                span,
                NodeKind::VariableDeclaration,
                (kind as u8) | ((declare as u8) << 3u8),
                NodePayload {
                    variable_declaration: VariableDeclarationPayload {
                        declarators: (declarators).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn variable_declarator(
            &mut self,
            span: Span,
            id: BindingPattern<B>,
            type_annotation: Option<TsTypeAnnotation<B>>,
            init: Option<Expr<B>>,
            definite: bool,
        ) -> VariableDeclarator<B> {
            let _extra_data = [
                ExtraDataUnit {
                    optional_node_id: (type_annotation)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    optional_node_id: (init).map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            VariableDeclarator(self.add_node(
                span,
                NodeKind::VariableDeclarator,
                (definite as u8),
                NodePayload {
                    variable_declarator: VariableDeclaratorPayload {
                        id: BindingPattern((id).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn if_statement(
            &mut self,
            span: Span,
            test: Expr<B>,
            consequent: Stmt<B>,
            alternate: Option<Stmt<B>>,
        ) -> IfStatement<B> {
            let _extra_data = [
                ExtraDataUnit {
                    node_id: (consequent).node_id().into_raw(),
                },
                ExtraDataUnit {
                    optional_node_id: (alternate)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            IfStatement(self.add_node(
                span,
                NodeKind::IfStatement,
                0,
                NodePayload {
                    if_statement: IfStatementPayload {
                        test: Expr((test).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn switch_statement(
            &mut self,
            span: Span,
            discriminant: Expr<B>,
            cases: SubRange<SwitchCase<B>>,
        ) -> SwitchStatement<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    sub_range: (cases).rebrand(),
                })
                .units
            };
            let _extra_data = [_extra_field0[0], _extra_field0[1]];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            SwitchStatement(self.add_node(
                span,
                NodeKind::SwitchStatement,
                0,
                NodePayload {
                    switch_statement: SwitchStatementPayload {
                        discriminant: Expr((discriminant).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn switch_case(
            &mut self,
            span: Span,
            test: Option<Expr<B>>,
            consequent: SubRange<Stmt<B>>,
        ) -> SwitchCase<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    sub_range: (consequent).rebrand(),
                })
                .units
            };
            let _extra_data = [_extra_field0[0], _extra_field0[1]];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            SwitchCase(self.add_node(
                span,
                NodeKind::SwitchCase,
                0,
                NodePayload {
                    switch_case: SwitchCasePayload {
                        test: test.map_or(u32::MAX, |node| node.node_id().index() as u32),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn for_statement(
            &mut self,
            span: Span,
            init: Option<ForStatementInit<B>>,
            test: Option<Expr<B>>,
            update: Option<Expr<B>>,
            body: Stmt<B>,
        ) -> ForStatement<B> {
            let _extra_data = [
                ExtraDataUnit {
                    optional_node_id: (test).map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    optional_node_id: (update)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    node_id: (body).node_id().into_raw(),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            ForStatement(self.add_node(
                span,
                NodeKind::ForStatement,
                0,
                NodePayload {
                    for_statement: ForStatementPayload {
                        init: init.map_or(u32::MAX, |node| node.node_id().index() as u32),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn for_in_statement(
            &mut self,
            span: Span,
            left: ForStatementLeft<B>,
            right: Expr<B>,
            body: Stmt<B>,
        ) -> ForInStatement<B> {
            let _extra_data = [
                ExtraDataUnit {
                    node_id: (right).node_id().into_raw(),
                },
                ExtraDataUnit {
                    node_id: (body).node_id().into_raw(),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            ForInStatement(self.add_node(
                span,
                NodeKind::ForInStatement,
                0,
                NodePayload {
                    for_in_statement: ForInStatementPayload {
                        left: ForStatementLeft((left).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn for_of_statement(
            &mut self,
            span: Span,
            left: ForStatementLeft<B>,
            right: Expr<B>,
            body: Stmt<B>,
            r#await: bool,
        ) -> ForOfStatement<B> {
            let _extra_data = [
                ExtraDataUnit {
                    node_id: (right).node_id().into_raw(),
                },
                ExtraDataUnit {
                    node_id: (body).node_id().into_raw(),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            ForOfStatement(self.add_node(
                span,
                NodeKind::ForOfStatement,
                (r#await as u8),
                NodePayload {
                    for_of_statement: ForOfStatementPayload {
                        left: ForStatementLeft((left).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn try_statement(
            &mut self,
            span: Span,
            block: BlockStatement<B>,
            handler: Option<CatchClause<B>>,
            finalizer: Option<BlockStatement<B>>,
        ) -> TryStatement<B> {
            let _extra_data = [
                ExtraDataUnit {
                    optional_node_id: (handler)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    optional_node_id: (finalizer)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            TryStatement(self.add_node(
                span,
                NodeKind::TryStatement,
                0,
                NodePayload {
                    try_statement: TryStatementPayload {
                        block: BlockStatement((block).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn catch_clause(
            &mut self,
            span: Span,
            param: Option<BindingPattern<B>>,
            type_annotation: Option<TsTypeAnnotation<B>>,
            body: BlockStatement<B>,
        ) -> CatchClause<B> {
            let _extra_data = [
                ExtraDataUnit {
                    optional_node_id: (type_annotation)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    node_id: (body).node_id().into_raw(),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            CatchClause(self.add_node(
                span,
                NodeKind::CatchClause,
                0,
                NodePayload {
                    catch_clause: CatchClausePayload {
                        param: param.map_or(u32::MAX, |node| node.node_id().index() as u32),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn break_statement(
            &mut self,
            span: Span,
            label: Option<LabelIdentifier<B>>,
        ) -> BreakStatement<B> {
            BreakStatement(self.add_node(
                span,
                NodeKind::BreakStatement,
                0,
                NodePayload {
                    break_statement: BreakStatementPayload {
                        label: label.map_or(u32::MAX, |node| node.node_id().index() as u32),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn continue_statement(
            &mut self,
            span: Span,
            label: Option<LabelIdentifier<B>>,
        ) -> ContinueStatement<B> {
            ContinueStatement(self.add_node(
                span,
                NodeKind::ContinueStatement,
                0,
                NodePayload {
                    continue_statement: ContinueStatementPayload {
                        label: label.map_or(u32::MAX, |node| node.node_id().index() as u32),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn labeled_statement(
            &mut self,
            span: Span,
            label: LabelIdentifier<B>,
            body: Stmt<B>,
        ) -> LabeledStatement<B> {
            LabeledStatement(self.add_node(
                span,
                NodeKind::LabeledStatement,
                0,
                NodePayload {
                    labeled_statement: LabeledStatementPayload {
                        label: LabelIdentifier((label).0.into_raw()),
                        body: Stmt((body).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn expression_statement(
            &mut self,
            span: Span,
            expression: Expr<B>,
        ) -> ExpressionStatement<B> {
            ExpressionStatement(self.add_node(
                span,
                NodeKind::ExpressionStatement,
                0,
                NodePayload {
                    expression_statement: ExpressionStatementPayload {
                        expression: Expr((expression).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn return_statement(
            &mut self,
            span: Span,
            argument: Option<Expr<B>>,
        ) -> ReturnStatement<B> {
            ReturnStatement(self.add_node(
                span,
                NodeKind::ReturnStatement,
                0,
                NodePayload {
                    return_statement: ReturnStatementPayload {
                        argument: argument.map_or(u32::MAX, |node| node.node_id().index() as u32),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn throw_statement(&mut self, span: Span, argument: Expr<B>) -> ThrowStatement<B> {
            ThrowStatement(self.add_node(
                span,
                NodeKind::ThrowStatement,
                0,
                NodePayload {
                    throw_statement: ThrowStatementPayload {
                        argument: Expr((argument).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn debugger_statement(&mut self, span: Span) -> DebuggerStatement<B> {
            DebuggerStatement(self.add_node(
                span,
                NodeKind::DebuggerStatement,
                0,
                NodePayload { raw: [0; 8] },
            ))
        }
        #[inline]
        pub fn empty_statement(&mut self, span: Span) -> EmptyStatement<B> {
            EmptyStatement(self.add_node(
                span,
                NodeKind::EmptyStatement,
                0,
                NodePayload { raw: [0; 8] },
            ))
        }
        #[inline]
        pub fn directive(
            &mut self,
            span: Span,
            expression: StringLiteral<B>,
            value: AstUtf8<B>,
        ) -> Directive<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    utf8: (value).rebrand(),
                })
                .units
            };
            let _extra_data = [_extra_field0[0], _extra_field0[1]];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            Directive(self.add_node(
                span,
                NodeKind::Directive,
                0,
                NodePayload {
                    directive: DirectivePayload {
                        expression: StringLiteral((expression).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn decorator(&mut self, span: Span, expression: Expr<B>) -> Decorator<B> {
            Decorator(self.add_node(
                span,
                NodeKind::Decorator,
                0,
                NodePayload {
                    decorator: DecoratorPayload {
                        expression: Expr((expression).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn class(
            &mut self,
            span: Span,
            class_type: ClassType,
            decorators: SubRange<Decorator<B>>,
            id: Option<BindingIdentifier<B>>,
            type_parameters: Option<TsTypeParameterDeclaration<B>>,
            super_class: Option<Expr<B>>,
            super_type_arguments: Option<TsTypeParameterInstantiation<B>>,
            implements: SubRange<TsClassImplements<B>>,
            body: ClassBody<B>,
            r#abstract: bool,
            declare: bool,
        ) -> Class<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    sub_range: (decorators).rebrand(),
                })
                .units
            };
            let _extra_field4 = unsafe {
                (ExtraData {
                    sub_range: (implements).rebrand(),
                })
                .units
            };
            let _extra_data = [
                _extra_field0[0],
                _extra_field0[1],
                ExtraDataUnit {
                    optional_node_id: (type_parameters)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    optional_node_id: (super_class)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    optional_node_id: (super_type_arguments)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                _extra_field4[0],
                _extra_field4[1],
                ExtraDataUnit {
                    node_id: (body).node_id().into_raw(),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            Class(self.add_node(
                span,
                NodeKind::Class,
                (class_type as u8) | ((r#abstract as u8) << 1u8) | ((declare as u8) << 2u8),
                NodePayload {
                    class: ClassPayload {
                        id: id.map_or(u32::MAX, |node| node.node_id().index() as u32),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn class_body(&mut self, span: Span, body: SubRange<ClassElement<B>>) -> ClassBody<B> {
            ClassBody(self.add_node(
                span,
                NodeKind::ClassBody,
                0,
                NodePayload {
                    class_body: ClassBodyPayload {
                        body: (body).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn method_definition(
            &mut self,
            span: Span,
            decorators: SubRange<Decorator<B>>,
            key: PropertyKey<B>,
            value: Function<B>,
            kind: MethodDefinitionKind,
            computed: bool,
            r#static: bool,
            r#override: bool,
            optional: bool,
            r#abstract: bool,
            accessibility: Accessibility,
        ) -> MethodDefinition<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    sub_range: (decorators).rebrand(),
                })
                .units
            };
            let _extra_data = [
                _extra_field0[0],
                _extra_field0[1],
                ExtraDataUnit {
                    node_id: (key).node_id().into_raw(),
                },
                ExtraDataUnit {
                    node_id: (value).node_id().into_raw(),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            MethodDefinition(self.add_node(
                span,
                NodeKind::MethodDefinition,
                (kind as u8)
                    | ((computed as u8) << 2u8)
                    | ((r#static as u8) << 3u8)
                    | ((r#override as u8) << 4u8)
                    | ((optional as u8) << 5u8)
                    | ((r#abstract as u8) << 6u8),
                NodePayload {
                    method_definition: MethodDefinitionPayload {
                        accessibility,
                        _pad0: [0; 3usize],
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn property_definition(
            &mut self,
            span: Span,
            decorators: SubRange<Decorator<B>>,
            key: PropertyKey<B>,
            type_annotation: Option<TsTypeAnnotation<B>>,
            value: Option<Expr<B>>,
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
        ) -> PropertyDefinition<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    sub_range: (decorators).rebrand(),
                })
                .units
            };
            let _extra_data = [
                _extra_field0[0],
                _extra_field0[1],
                ExtraDataUnit {
                    node_id: (key).node_id().into_raw(),
                },
                ExtraDataUnit {
                    optional_node_id: (type_annotation)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    optional_node_id: (value)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            PropertyDefinition(self.add_node(
                span,
                NodeKind::PropertyDefinition,
                (computed as u8)
                    | ((r#static as u8) << 1u8)
                    | ((accessor as u8) << 2u8)
                    | ((declare as u8) << 3u8)
                    | ((r#override as u8) << 4u8)
                    | ((optional as u8) << 5u8)
                    | ((definite as u8) << 6u8)
                    | ((readonly as u8) << 7u8),
                NodePayload {
                    property_definition: PropertyDefinitionPayload {
                        r#abstract,
                        accessibility,
                        _pad0: [0; 2usize],
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn static_block(&mut self, span: Span, body: SubRange<Stmt<B>>) -> StaticBlock<B> {
            StaticBlock(self.add_node(
                span,
                NodeKind::StaticBlock,
                0,
                NodePayload {
                    static_block: StaticBlockPayload {
                        body: (body).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn function(
            &mut self,
            span: Span,
            function_type: FunctionType,
            id: Option<BindingIdentifier<B>>,
            type_parameters: Option<TsTypeParameterDeclaration<B>>,
            this_param: Option<TsThisParameter<B>>,
            params: FormalParameters<B>,
            return_type: Option<TsTypeAnnotation<B>>,
            body: FunctionBody<B>,
            generator: bool,
            r#async: bool,
        ) -> Function<B> {
            let _extra_data = [
                ExtraDataUnit {
                    optional_node_id: (type_parameters)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    optional_node_id: (this_param)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    node_id: (params).node_id().into_raw(),
                },
                ExtraDataUnit {
                    optional_node_id: (return_type)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    node_id: (body).node_id().into_raw(),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            Function(self.add_node(
                span,
                NodeKind::Function,
                (function_type as u8) | ((generator as u8) << 1u8) | ((r#async as u8) << 2u8),
                NodePayload {
                    function: FunctionPayload {
                        id: id.map_or(u32::MAX, |node| node.node_id().index() as u32),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn function_body(
            &mut self,
            span: Span,
            directives: SubRange<Directive<B>>,
            body: SubRange<Stmt<B>>,
        ) -> FunctionBody<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    sub_range: (directives).rebrand(),
                })
                .units
            };
            let _extra_field1 = unsafe {
                (ExtraData {
                    sub_range: (body).rebrand(),
                })
                .units
            };
            let _extra_data = [
                _extra_field0[0],
                _extra_field0[1],
                _extra_field1[0],
                _extra_field1[1],
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            FunctionBody(self.add_node(
                span,
                NodeKind::FunctionBody,
                0,
                NodePayload {
                    function_body: FunctionBodyPayload {
                        _pad0: [0; 4usize],
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn block_statement(
            &mut self,
            span: Span,
            body: SubRange<Stmt<B>>,
        ) -> BlockStatement<B> {
            BlockStatement(self.add_node(
                span,
                NodeKind::BlockStatement,
                0,
                NodePayload {
                    block_statement: BlockStatementPayload {
                        body: (body).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn while_statement(
            &mut self,
            span: Span,
            test: Expr<B>,
            body: Stmt<B>,
        ) -> WhileStatement<B> {
            WhileStatement(self.add_node(
                span,
                NodeKind::WhileStatement,
                0,
                NodePayload {
                    while_statement: WhileStatementPayload {
                        test: Expr((test).0.into_raw()),
                        body: Stmt((body).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn do_while_statement(
            &mut self,
            span: Span,
            body: Stmt<B>,
            test: Expr<B>,
        ) -> DoWhileStatement<B> {
            DoWhileStatement(self.add_node(
                span,
                NodeKind::DoWhileStatement,
                0,
                NodePayload {
                    do_while_statement: DoWhileStatementPayload {
                        body: Stmt((body).0.into_raw()),
                        test: Expr((test).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn with_statement(
            &mut self,
            span: Span,
            object: Expr<B>,
            body: Stmt<B>,
        ) -> WithStatement<B> {
            WithStatement(self.add_node(
                span,
                NodeKind::WithStatement,
                0,
                NodePayload {
                    with_statement: WithStatementPayload {
                        object: Expr((object).0.into_raw()),
                        body: Stmt((body).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn formal_parameters(
            &mut self,
            span: Span,
            items: SubRange<FormalParameterItem<B>>,
            rest: Option<FormalParameterRest<B>>,
            kind: FormalParameterKind,
        ) -> FormalParameters<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    sub_range: (items).rebrand(),
                })
                .units
            };
            let _extra_data = [_extra_field0[0], _extra_field0[1]];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            FormalParameters(self.add_node(
                span,
                NodeKind::FormalParameters,
                (kind as u8),
                NodePayload {
                    formal_parameters: FormalParametersPayload {
                        rest: rest.map_or(u32::MAX, |node| node.node_id().index() as u32),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn formal_parameter(
            &mut self,
            span: Span,
            decorators: SubRange<Decorator<B>>,
            pattern: FormalParameterPattern<B>,
            type_annotation: Option<TsTypeAnnotation<B>>,
            initializer: Option<Expr<B>>,
            optional: bool,
        ) -> FormalParameter<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    sub_range: (decorators).rebrand(),
                })
                .units
            };
            let _extra_data = [
                _extra_field0[0],
                _extra_field0[1],
                ExtraDataUnit {
                    optional_node_id: (type_annotation)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    optional_node_id: (initializer)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            FormalParameter(self.add_node(
                span,
                NodeKind::FormalParameter,
                (optional as u8),
                NodePayload {
                    formal_parameter: FormalParameterPayload {
                        pattern: FormalParameterPattern((pattern).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn formal_parameter_rest(
            &mut self,
            span: Span,
            decorators: SubRange<Decorator<B>>,
            argument: FormalParameterPattern<B>,
            type_annotation: Option<TsTypeAnnotation<B>>,
        ) -> FormalParameterRest<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    sub_range: (decorators).rebrand(),
                })
                .units
            };
            let _extra_data = [
                _extra_field0[0],
                _extra_field0[1],
                ExtraDataUnit {
                    optional_node_id: (type_annotation)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            FormalParameterRest(self.add_node(
                span,
                NodeKind::FormalParameterRest,
                0,
                NodePayload {
                    formal_parameter_rest: FormalParameterRestPayload {
                        argument: FormalParameterPattern((argument).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn array_expression(
            &mut self,
            span: Span,
            elements: SubRange<Option<Argument<B>>>,
        ) -> ArrayExpression<B> {
            ArrayExpression(self.add_node(
                span,
                NodeKind::ArrayExpression,
                0,
                NodePayload {
                    array_expression: ArrayExpressionPayload {
                        elements: (elements).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn object_expression(
            &mut self,
            span: Span,
            properties: SubRange<ObjectPropertyKind<B>>,
        ) -> ObjectExpression<B> {
            ObjectExpression(self.add_node(
                span,
                NodeKind::ObjectExpression,
                0,
                NodePayload {
                    object_expression: ObjectExpressionPayload {
                        properties: (properties).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn spread_element(&mut self, span: Span, argument: Expr<B>) -> SpreadElement<B> {
            SpreadElement(self.add_node(
                span,
                NodeKind::SpreadElement,
                0,
                NodePayload {
                    spread_element: SpreadElementPayload {
                        argument: Expr((argument).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn object_property(
            &mut self,
            span: Span,
            key: PropertyKey<B>,
            value: Expr<B>,
            kind: PropertyKind,
            method: bool,
            shorthand: bool,
            computed: bool,
        ) -> ObjectProperty<B> {
            ObjectProperty(self.add_node(
                span,
                NodeKind::ObjectProperty,
                (kind as u8)
                    | ((method as u8) << 2u8)
                    | ((shorthand as u8) << 3u8)
                    | ((computed as u8) << 4u8),
                NodePayload {
                    object_property: ObjectPropertyPayload {
                        key: PropertyKey((key).0.into_raw()),
                        value: Expr((value).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn parenthesized_expression(
            &mut self,
            span: Span,
            expression: Expr<B>,
        ) -> ParenthesizedExpression<B> {
            ParenthesizedExpression(self.add_node(
                span,
                NodeKind::ParenthesizedExpression,
                0,
                NodePayload {
                    parenthesized_expression: ParenthesizedExpressionPayload {
                        expression: Expr((expression).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn arrow_function_expression(
            &mut self,
            span: Span,
            expression: bool,
            r#async: bool,
            type_parameters: Option<TsTypeParameterDeclaration<B>>,
            params: FormalParameters<B>,
            return_type: Option<TsTypeAnnotation<B>>,
            body: ArrowFunctionBody<B>,
        ) -> ArrowFunctionExpression<B> {
            let _extra_data = [
                ExtraDataUnit {
                    node_id: (params).node_id().into_raw(),
                },
                ExtraDataUnit {
                    optional_node_id: (return_type)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    node_id: (body).node_id().into_raw(),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            ArrowFunctionExpression(self.add_node(
                span,
                NodeKind::ArrowFunctionExpression,
                (expression as u8) | ((r#async as u8) << 1u8),
                NodePayload {
                    arrow_function_expression: ArrowFunctionExpressionPayload {
                        type_parameters:
                            type_parameters.map_or(u32::MAX, |node| node.node_id().index() as u32),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn sequence_expression(
            &mut self,
            span: Span,
            expressions: SubRange<Expr<B>>,
        ) -> SequenceExpression<B> {
            SequenceExpression(self.add_node(
                span,
                NodeKind::SequenceExpression,
                0,
                NodePayload {
                    sequence_expression: SequenceExpressionPayload {
                        expressions: (expressions).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn member_expression(
            &mut self,
            span: Span,
            object: Expr<B>,
            property: PropertyKey<B>,
            computed: bool,
            optional: bool,
        ) -> MemberExpression<B> {
            MemberExpression(self.add_node(
                span,
                NodeKind::MemberExpression,
                (computed as u8) | ((optional as u8) << 1u8),
                NodePayload {
                    member_expression: MemberExpressionPayload {
                        object: Expr((object).0.into_raw()),
                        property: PropertyKey((property).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn call_expression(
            &mut self,
            span: Span,
            callee: Expr<B>,
            type_arguments: Option<TsTypeParameterInstantiation<B>>,
            arguments: SubRange<Argument<B>>,
            optional: bool,
            pure: bool,
        ) -> CallExpression<B> {
            let _extra_field1 = unsafe {
                (ExtraData {
                    sub_range: (arguments).rebrand(),
                })
                .units
            };
            let _extra_data = [
                ExtraDataUnit {
                    optional_node_id: (type_arguments)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                _extra_field1[0],
                _extra_field1[1],
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            CallExpression(self.add_node(
                span,
                NodeKind::CallExpression,
                (optional as u8) | ((pure as u8) << 1u8),
                NodePayload {
                    call_expression: CallExpressionPayload {
                        callee: Expr((callee).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn chain_expression(&mut self, span: Span, expression: Expr<B>) -> ChainExpression<B> {
            ChainExpression(self.add_node(
                span,
                NodeKind::ChainExpression,
                0,
                NodePayload {
                    chain_expression: ChainExpressionPayload {
                        expression: Expr((expression).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn tagged_template_expression(
            &mut self,
            span: Span,
            tag: Expr<B>,
            type_arguments: Option<TsTypeParameterInstantiation<B>>,
            quasi: TemplateLiteral<B>,
        ) -> TaggedTemplateExpression<B> {
            let _extra_data = [
                ExtraDataUnit {
                    optional_node_id: (type_arguments)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    node_id: (quasi).node_id().into_raw(),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            TaggedTemplateExpression(self.add_node(
                span,
                NodeKind::TaggedTemplateExpression,
                0,
                NodePayload {
                    tagged_template_expression: TaggedTemplateExpressionPayload {
                        tag: Expr((tag).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn new_expression(
            &mut self,
            span: Span,
            callee: Expr<B>,
            type_arguments: Option<TsTypeParameterInstantiation<B>>,
            arguments: SubRange<Argument<B>>,
        ) -> NewExpression<B> {
            let _extra_field1 = unsafe {
                (ExtraData {
                    sub_range: (arguments).rebrand(),
                })
                .units
            };
            let _extra_data = [
                ExtraDataUnit {
                    optional_node_id: (type_arguments)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                _extra_field1[0],
                _extra_field1[1],
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            NewExpression(self.add_node(
                span,
                NodeKind::NewExpression,
                0,
                NodePayload {
                    new_expression: NewExpressionPayload {
                        callee: Expr((callee).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn await_expression(&mut self, span: Span, argument: Expr<B>) -> AwaitExpression<B> {
            AwaitExpression(self.add_node(
                span,
                NodeKind::AwaitExpression,
                0,
                NodePayload {
                    await_expression: AwaitExpressionPayload {
                        argument: Expr((argument).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn yield_expression(
            &mut self,
            span: Span,
            argument: Option<Expr<B>>,
            delegate: bool,
        ) -> YieldExpression<B> {
            YieldExpression(self.add_node(
                span,
                NodeKind::YieldExpression,
                (delegate as u8),
                NodePayload {
                    yield_expression: YieldExpressionPayload {
                        argument: argument.map_or(u32::MAX, |node| node.node_id().index() as u32),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn meta_property(
            &mut self,
            span: Span,
            meta: IdentifierName<B>,
            property: IdentifierName<B>,
        ) -> MetaProperty<B> {
            MetaProperty(self.add_node(
                span,
                NodeKind::MetaProperty,
                0,
                NodePayload {
                    meta_property: MetaPropertyPayload {
                        meta: IdentifierName((meta).0.into_raw()),
                        property: IdentifierName((property).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn import_expression(
            &mut self,
            span: Span,
            source: Expr<B>,
            options: Option<Expr<B>>,
            phase: Option<ImportPhase>,
            sync: bool,
        ) -> ImportExpression<B> {
            let _extra_data = [
                ExtraDataUnit {
                    optional_node_id: (options)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    optional_import_phase: (phase).map_or(u32::from(u8::MAX), |phase| phase as u32),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            ImportExpression(self.add_node(
                span,
                NodeKind::ImportExpression,
                (sync as u8),
                NodePayload {
                    import_expression: ImportExpressionPayload {
                        source: Expr((source).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn import_declaration(
            &mut self,
            span: Span,
            specifiers: SubRange<ImportDeclarationSpecifier<B>>,
            source: StringLiteral<B>,
            attributes: SubRange<ImportAttribute<B>>,
            phase: Option<ImportPhase>,
            import_kind: ImportOrExportKind,
        ) -> ImportDeclaration<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    sub_range: (specifiers).rebrand(),
                })
                .units
            };
            let _extra_field1 = unsafe {
                (ExtraData {
                    sub_range: (attributes).rebrand(),
                })
                .units
            };
            let _extra_data = [
                _extra_field0[0],
                _extra_field0[1],
                _extra_field1[0],
                _extra_field1[1],
                ExtraDataUnit {
                    optional_import_phase: (phase).map_or(u32::from(u8::MAX), |phase| phase as u32),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            ImportDeclaration(self.add_node(
                span,
                NodeKind::ImportDeclaration,
                (import_kind as u8),
                NodePayload {
                    import_declaration: ImportDeclarationPayload {
                        source: StringLiteral((source).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn import_specifier(
            &mut self,
            span: Span,
            imported: ModuleExportName<B>,
            local: BindingIdentifier<B>,
            import_kind: ImportOrExportKind,
        ) -> ImportSpecifier<B> {
            ImportSpecifier(self.add_node(
                span,
                NodeKind::ImportSpecifier,
                (import_kind as u8),
                NodePayload {
                    import_specifier: ImportSpecifierPayload {
                        imported: ModuleExportName((imported).0.into_raw()),
                        local: BindingIdentifier((local).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn import_default_specifier(
            &mut self,
            span: Span,
            local: BindingIdentifier<B>,
        ) -> ImportDefaultSpecifier<B> {
            ImportDefaultSpecifier(self.add_node(
                span,
                NodeKind::ImportDefaultSpecifier,
                0,
                NodePayload {
                    import_default_specifier: ImportDefaultSpecifierPayload {
                        local: BindingIdentifier((local).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn import_namespace_specifier(
            &mut self,
            span: Span,
            local: BindingIdentifier<B>,
        ) -> ImportNamespaceSpecifier<B> {
            ImportNamespaceSpecifier(self.add_node(
                span,
                NodeKind::ImportNamespaceSpecifier,
                0,
                NodePayload {
                    import_namespace_specifier: ImportNamespaceSpecifierPayload {
                        local: BindingIdentifier((local).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn import_attribute(
            &mut self,
            span: Span,
            key: ModuleExportName<B>,
            value: StringLiteral<B>,
        ) -> ImportAttribute<B> {
            ImportAttribute(self.add_node(
                span,
                NodeKind::ImportAttribute,
                0,
                NodePayload {
                    import_attribute: ImportAttributePayload {
                        key: ModuleExportName((key).0.into_raw()),
                        value: StringLiteral((value).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn export_named_declaration(
            &mut self,
            span: Span,
            declaration: Option<Decl<B>>,
            specifiers: SubRange<ExportSpecifier<B>>,
            source: Option<StringLiteral<B>>,
            attributes: SubRange<ImportAttribute<B>>,
            export_kind: ImportOrExportKind,
        ) -> ExportNamedDeclaration<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    sub_range: (specifiers).rebrand(),
                })
                .units
            };
            let _extra_field2 = unsafe {
                (ExtraData {
                    sub_range: (attributes).rebrand(),
                })
                .units
            };
            let _extra_data = [
                _extra_field0[0],
                _extra_field0[1],
                ExtraDataUnit {
                    optional_node_id: (source)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                _extra_field2[0],
                _extra_field2[1],
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            ExportNamedDeclaration(self.add_node(
                span,
                NodeKind::ExportNamedDeclaration,
                (export_kind as u8),
                NodePayload {
                    export_named_declaration: ExportNamedDeclarationPayload {
                        declaration:
                            declaration.map_or(u32::MAX, |node| node.node_id().index() as u32),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn export_default_declaration(
            &mut self,
            span: Span,
            declaration: ExportDefaultDeclarationKind<B>,
        ) -> ExportDefaultDeclaration<B> {
            ExportDefaultDeclaration(self.add_node(
                span,
                NodeKind::ExportDefaultDeclaration,
                0,
                NodePayload {
                    export_default_declaration: ExportDefaultDeclarationPayload {
                        declaration: ExportDefaultDeclarationKind((declaration).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn export_all_declaration(
            &mut self,
            span: Span,
            exported: Option<ModuleExportName<B>>,
            source: StringLiteral<B>,
            attributes: SubRange<ImportAttribute<B>>,
            export_kind: ImportOrExportKind,
        ) -> ExportAllDeclaration<B> {
            let _extra_field1 = unsafe {
                (ExtraData {
                    sub_range: (attributes).rebrand(),
                })
                .units
            };
            let _extra_data = [
                ExtraDataUnit {
                    node_id: (source).node_id().into_raw(),
                },
                _extra_field1[0],
                _extra_field1[1],
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            ExportAllDeclaration(self.add_node(
                span,
                NodeKind::ExportAllDeclaration,
                (export_kind as u8),
                NodePayload {
                    export_all_declaration: ExportAllDeclarationPayload {
                        exported: exported.map_or(u32::MAX, |node| node.node_id().index() as u32),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn export_specifier(
            &mut self,
            span: Span,
            local: ModuleExportName<B>,
            exported: ModuleExportName<B>,
            export_kind: ImportOrExportKind,
        ) -> ExportSpecifier<B> {
            ExportSpecifier(self.add_node(
                span,
                NodeKind::ExportSpecifier,
                (export_kind as u8),
                NodePayload {
                    export_specifier: ExportSpecifierPayload {
                        local: ModuleExportName((local).0.into_raw()),
                        exported: ModuleExportName((exported).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn hashbang(&mut self, span: Span, value: AstUtf8<B>) -> Hashbang<B> {
            Hashbang(self.add_node(
                span,
                NodeKind::Hashbang,
                0,
                NodePayload {
                    hashbang: HashbangPayload {
                        value: (value).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_function(
            &mut self,
            span: Span,
            id: Option<BindingIdentifier<B>>,
            type_parameters: Option<TsTypeParameterDeclaration<B>>,
            this_param: Option<TsThisParameter<B>>,
            params: FormalParameters<B>,
            return_type: Option<TsTypeAnnotation<B>>,
            generator: bool,
            r#async: bool,
            declare: bool,
        ) -> TsFunction<B> {
            let _extra_data = [
                ExtraDataUnit {
                    optional_node_id: (type_parameters)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    optional_node_id: (this_param)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    node_id: (params).node_id().into_raw(),
                },
                ExtraDataUnit {
                    optional_node_id: (return_type)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            TsFunction(self.add_node(
                span,
                NodeKind::TsFunction,
                (generator as u8) | ((r#async as u8) << 1u8) | ((declare as u8) << 2u8),
                NodePayload {
                    ts_function: TsFunctionPayload {
                        id: id.map_or(u32::MAX, |node| node.node_id().index() as u32),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_method_definition(
            &mut self,
            span: Span,
            decorators: SubRange<Decorator<B>>,
            key: PropertyKey<B>,
            value: TsFunction<B>,
            kind: MethodDefinitionKind,
            computed: bool,
            r#static: bool,
            r#override: bool,
            optional: bool,
            r#abstract: bool,
            accessibility: Accessibility,
        ) -> TsMethodDefinition<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    sub_range: (decorators).rebrand(),
                })
                .units
            };
            let _extra_data = [
                _extra_field0[0],
                _extra_field0[1],
                ExtraDataUnit {
                    node_id: (key).node_id().into_raw(),
                },
                ExtraDataUnit {
                    node_id: (value).node_id().into_raw(),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            TsMethodDefinition(self.add_node(
                span,
                NodeKind::TsMethodDefinition,
                (kind as u8)
                    | ((computed as u8) << 2u8)
                    | ((r#static as u8) << 3u8)
                    | ((r#override as u8) << 4u8)
                    | ((optional as u8) << 5u8)
                    | ((r#abstract as u8) << 6u8),
                NodePayload {
                    ts_method_definition: TsMethodDefinitionPayload {
                        accessibility,
                        _pad0: [0; 3usize],
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_type_annotation(
            &mut self,
            span: Span,
            type_annotation: TsType<B>,
        ) -> TsTypeAnnotation<B> {
            TsTypeAnnotation(self.add_node(
                span,
                NodeKind::TsTypeAnnotation,
                0,
                NodePayload {
                    ts_type_annotation: TsTypeAnnotationPayload {
                        type_annotation: TsType((type_annotation).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_any_keyword(&mut self, span: Span) -> TsAnyKeyword<B> {
            TsAnyKeyword(self.add_node(
                span,
                NodeKind::TsAnyKeyword,
                0,
                NodePayload { raw: [0; 8] },
            ))
        }
        #[inline]
        pub fn ts_unknown_keyword(&mut self, span: Span) -> TsUnknownKeyword<B> {
            TsUnknownKeyword(self.add_node(
                span,
                NodeKind::TsUnknownKeyword,
                0,
                NodePayload { raw: [0; 8] },
            ))
        }
        #[inline]
        pub fn ts_never_keyword(&mut self, span: Span) -> TsNeverKeyword<B> {
            TsNeverKeyword(self.add_node(
                span,
                NodeKind::TsNeverKeyword,
                0,
                NodePayload { raw: [0; 8] },
            ))
        }
        #[inline]
        pub fn ts_void_keyword(&mut self, span: Span) -> TsVoidKeyword<B> {
            TsVoidKeyword(self.add_node(
                span,
                NodeKind::TsVoidKeyword,
                0,
                NodePayload { raw: [0; 8] },
            ))
        }
        #[inline]
        pub fn ts_null_keyword(&mut self, span: Span) -> TsNullKeyword<B> {
            TsNullKeyword(self.add_node(
                span,
                NodeKind::TsNullKeyword,
                0,
                NodePayload { raw: [0; 8] },
            ))
        }
        #[inline]
        pub fn ts_undefined_keyword(&mut self, span: Span) -> TsUndefinedKeyword<B> {
            TsUndefinedKeyword(self.add_node(
                span,
                NodeKind::TsUndefinedKeyword,
                0,
                NodePayload { raw: [0; 8] },
            ))
        }
        #[inline]
        pub fn ts_string_keyword(&mut self, span: Span) -> TsStringKeyword<B> {
            TsStringKeyword(self.add_node(
                span,
                NodeKind::TsStringKeyword,
                0,
                NodePayload { raw: [0; 8] },
            ))
        }
        #[inline]
        pub fn ts_number_keyword(&mut self, span: Span) -> TsNumberKeyword<B> {
            TsNumberKeyword(self.add_node(
                span,
                NodeKind::TsNumberKeyword,
                0,
                NodePayload { raw: [0; 8] },
            ))
        }
        #[inline]
        pub fn ts_big_int_keyword(&mut self, span: Span) -> TsBigIntKeyword<B> {
            TsBigIntKeyword(self.add_node(
                span,
                NodeKind::TsBigIntKeyword,
                0,
                NodePayload { raw: [0; 8] },
            ))
        }
        #[inline]
        pub fn ts_boolean_keyword(&mut self, span: Span) -> TsBooleanKeyword<B> {
            TsBooleanKeyword(self.add_node(
                span,
                NodeKind::TsBooleanKeyword,
                0,
                NodePayload { raw: [0; 8] },
            ))
        }
        #[inline]
        pub fn ts_symbol_keyword(&mut self, span: Span) -> TsSymbolKeyword<B> {
            TsSymbolKeyword(self.add_node(
                span,
                NodeKind::TsSymbolKeyword,
                0,
                NodePayload { raw: [0; 8] },
            ))
        }
        #[inline]
        pub fn ts_object_keyword(&mut self, span: Span) -> TsObjectKeyword<B> {
            TsObjectKeyword(self.add_node(
                span,
                NodeKind::TsObjectKeyword,
                0,
                NodePayload { raw: [0; 8] },
            ))
        }
        #[inline]
        pub fn ts_intrinsic_keyword(&mut self, span: Span) -> TsIntrinsicKeyword<B> {
            TsIntrinsicKeyword(self.add_node(
                span,
                NodeKind::TsIntrinsicKeyword,
                0,
                NodePayload { raw: [0; 8] },
            ))
        }
        #[inline]
        pub fn ts_this_type(&mut self, span: Span) -> TsThisType<B> {
            TsThisType(self.add_node(span, NodeKind::TsThisType, 0, NodePayload { raw: [0; 8] }))
        }
        #[inline]
        pub fn ts_type_reference(
            &mut self,
            span: Span,
            type_name: TsTypeName<B>,
            type_arguments: Option<TsTypeParameterInstantiation<B>>,
        ) -> TsTypeReference<B> {
            TsTypeReference(self.add_node(
                span,
                NodeKind::TsTypeReference,
                0,
                NodePayload {
                    ts_type_reference: TsTypeReferencePayload {
                        type_name: TsTypeName((type_name).0.into_raw()),
                        type_arguments:
                            type_arguments.map_or(u32::MAX, |node| node.node_id().index() as u32),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_qualified_name(
            &mut self,
            span: Span,
            left: TsQualifiedNameLeft<B>,
            right: IdentifierName<B>,
        ) -> TsQualifiedName<B> {
            TsQualifiedName(self.add_node(
                span,
                NodeKind::TsQualifiedName,
                0,
                NodePayload {
                    ts_qualified_name: TsQualifiedNamePayload {
                        left: TsQualifiedNameLeft((left).0.into_raw()),
                        right: IdentifierName((right).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_type_query(
            &mut self,
            span: Span,
            expr_name: TsTypeQueryExprName<B>,
            type_arguments: Option<TsTypeParameterInstantiation<B>>,
        ) -> TsTypeQuery<B> {
            TsTypeQuery(self.add_node(
                span,
                NodeKind::TsTypeQuery,
                0,
                NodePayload {
                    ts_type_query: TsTypeQueryPayload {
                        expr_name: TsTypeQueryExprName((expr_name).0.into_raw()),
                        type_arguments:
                            type_arguments.map_or(u32::MAX, |node| node.node_id().index() as u32),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_import_type(
            &mut self,
            span: Span,
            source: StringLiteral<B>,
            options: Option<Expr<B>>,
            qualifier: Option<TsImportTypeQualifier<B>>,
            type_arguments: Option<TsTypeParameterInstantiation<B>>,
        ) -> TsImportType<B> {
            let _extra_data = [
                ExtraDataUnit {
                    optional_node_id: (options)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    optional_node_id: (qualifier)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    optional_node_id: (type_arguments)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            TsImportType(self.add_node(
                span,
                NodeKind::TsImportType,
                0,
                NodePayload {
                    ts_import_type: TsImportTypePayload {
                        source: StringLiteral((source).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_type_parameter(
            &mut self,
            span: Span,
            name: BindingIdentifier<B>,
            constraint: Option<TsType<B>>,
            default: Option<TsType<B>>,
            r#in: bool,
            out: bool,
            r#const: bool,
        ) -> TsTypeParameter<B> {
            let _extra_data = [
                ExtraDataUnit {
                    optional_node_id: (constraint)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    optional_node_id: (default)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            TsTypeParameter(self.add_node(
                span,
                NodeKind::TsTypeParameter,
                (r#in as u8) | ((out as u8) << 1u8) | ((r#const as u8) << 2u8),
                NodePayload {
                    ts_type_parameter: TsTypeParameterPayload {
                        name: BindingIdentifier((name).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_type_parameter_declaration(
            &mut self,
            span: Span,
            params: SubRange<TsTypeParameter<B>>,
        ) -> TsTypeParameterDeclaration<B> {
            TsTypeParameterDeclaration(self.add_node(
                span,
                NodeKind::TsTypeParameterDeclaration,
                0,
                NodePayload {
                    ts_type_parameter_declaration: TsTypeParameterDeclarationPayload {
                        params: (params).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_type_parameter_instantiation(
            &mut self,
            span: Span,
            params: SubRange<TsType<B>>,
        ) -> TsTypeParameterInstantiation<B> {
            TsTypeParameterInstantiation(self.add_node(
                span,
                NodeKind::TsTypeParameterInstantiation,
                0,
                NodePayload {
                    ts_type_parameter_instantiation: TsTypeParameterInstantiationPayload {
                        params: (params).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_literal_type(&mut self, span: Span, literal: TsLiteral<B>) -> TsLiteralType<B> {
            TsLiteralType(self.add_node(
                span,
                NodeKind::TsLiteralType,
                0,
                NodePayload {
                    ts_literal_type: TsLiteralTypePayload {
                        literal: TsLiteral((literal).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_template_literal_type(
            &mut self,
            span: Span,
            quasis: SubRange<TemplateElement<B>>,
            types: SubRange<TsType<B>>,
        ) -> TsTemplateLiteralType<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    sub_range: (quasis).rebrand(),
                })
                .units
            };
            let _extra_field1 = unsafe {
                (ExtraData {
                    sub_range: (types).rebrand(),
                })
                .units
            };
            let _extra_data = [
                _extra_field0[0],
                _extra_field0[1],
                _extra_field1[0],
                _extra_field1[1],
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            TsTemplateLiteralType(self.add_node(
                span,
                NodeKind::TsTemplateLiteralType,
                0,
                NodePayload {
                    ts_template_literal_type: TsTemplateLiteralTypePayload {
                        _pad0: [0; 4usize],
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_array_type(&mut self, span: Span, element_type: TsType<B>) -> TsArrayType<B> {
            TsArrayType(self.add_node(
                span,
                NodeKind::TsArrayType,
                0,
                NodePayload {
                    ts_array_type: TsArrayTypePayload {
                        element_type: TsType((element_type).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_indexed_access_type(
            &mut self,
            span: Span,
            object_type: TsType<B>,
            index_type: TsType<B>,
        ) -> TsIndexedAccessType<B> {
            TsIndexedAccessType(self.add_node(
                span,
                NodeKind::TsIndexedAccessType,
                0,
                NodePayload {
                    ts_indexed_access_type: TsIndexedAccessTypePayload {
                        object_type: TsType((object_type).0.into_raw()),
                        index_type: TsType((index_type).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_tuple_type(
            &mut self,
            span: Span,
            element_types: SubRange<TsTupleElement<B>>,
        ) -> TsTupleType<B> {
            TsTupleType(self.add_node(
                span,
                NodeKind::TsTupleType,
                0,
                NodePayload {
                    ts_tuple_type: TsTupleTypePayload {
                        element_types: (element_types).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_named_tuple_member(
            &mut self,
            span: Span,
            label: IdentifierName<B>,
            element_type: TsType<B>,
            optional: bool,
        ) -> TsNamedTupleMember<B> {
            TsNamedTupleMember(self.add_node(
                span,
                NodeKind::TsNamedTupleMember,
                (optional as u8),
                NodePayload {
                    ts_named_tuple_member: TsNamedTupleMemberPayload {
                        label: IdentifierName((label).0.into_raw()),
                        element_type: TsType((element_type).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_optional_type(
            &mut self,
            span: Span,
            type_annotation: TsType<B>,
        ) -> TsOptionalType<B> {
            TsOptionalType(self.add_node(
                span,
                NodeKind::TsOptionalType,
                0,
                NodePayload {
                    ts_optional_type: TsOptionalTypePayload {
                        type_annotation: TsType((type_annotation).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_rest_type(
            &mut self,
            span: Span,
            type_annotation: TsTupleElement<B>,
        ) -> TsRestType<B> {
            TsRestType(self.add_node(
                span,
                NodeKind::TsRestType,
                0,
                NodePayload {
                    ts_rest_type: TsRestTypePayload {
                        type_annotation: TsTupleElement((type_annotation).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_js_doc_nullable_type(
            &mut self,
            span: Span,
            type_annotation: TsType<B>,
            postfix: bool,
        ) -> TsJsDocNullableType<B> {
            TsJsDocNullableType(self.add_node(
                span,
                NodeKind::TsJsDocNullableType,
                (postfix as u8),
                NodePayload {
                    ts_js_doc_nullable_type: TsJsDocNullableTypePayload {
                        type_annotation: TsType((type_annotation).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_js_doc_non_nullable_type(
            &mut self,
            span: Span,
            type_annotation: TsType<B>,
            postfix: bool,
        ) -> TsJsDocNonNullableType<B> {
            TsJsDocNonNullableType(self.add_node(
                span,
                NodeKind::TsJsDocNonNullableType,
                (postfix as u8),
                NodePayload {
                    ts_js_doc_non_nullable_type: TsJsDocNonNullableTypePayload {
                        type_annotation: TsType((type_annotation).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_js_doc_unknown_type(&mut self, span: Span) -> TsJsDocUnknownType<B> {
            TsJsDocUnknownType(self.add_node(
                span,
                NodeKind::TsJsDocUnknownType,
                0,
                NodePayload { raw: [0; 8] },
            ))
        }
        #[inline]
        pub fn ts_union_type(&mut self, span: Span, types: SubRange<TsType<B>>) -> TsUnionType<B> {
            TsUnionType(self.add_node(
                span,
                NodeKind::TsUnionType,
                0,
                NodePayload {
                    ts_union_type: TsUnionTypePayload {
                        types: (types).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_intersection_type(
            &mut self,
            span: Span,
            types: SubRange<TsType<B>>,
        ) -> TsIntersectionType<B> {
            TsIntersectionType(self.add_node(
                span,
                NodeKind::TsIntersectionType,
                0,
                NodePayload {
                    ts_intersection_type: TsIntersectionTypePayload {
                        types: (types).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_conditional_type(
            &mut self,
            span: Span,
            check_type: TsType<B>,
            extends_type: TsType<B>,
            true_type: TsType<B>,
            false_type: TsType<B>,
        ) -> TsConditionalType<B> {
            let _extra_data = [
                ExtraDataUnit {
                    node_id: (extends_type).node_id().into_raw(),
                },
                ExtraDataUnit {
                    node_id: (true_type).node_id().into_raw(),
                },
                ExtraDataUnit {
                    node_id: (false_type).node_id().into_raw(),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            TsConditionalType(self.add_node(
                span,
                NodeKind::TsConditionalType,
                0,
                NodePayload {
                    ts_conditional_type: TsConditionalTypePayload {
                        check_type: TsType((check_type).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_infer_type(
            &mut self,
            span: Span,
            type_parameter: TsTypeParameter<B>,
        ) -> TsInferType<B> {
            TsInferType(self.add_node(
                span,
                NodeKind::TsInferType,
                0,
                NodePayload {
                    ts_infer_type: TsInferTypePayload {
                        type_parameter: TsTypeParameter((type_parameter).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_type_operator(
            &mut self,
            span: Span,
            operator: TsTypeOperatorKind,
            type_annotation: TsType<B>,
        ) -> TsTypeOperator<B> {
            TsTypeOperator(self.add_node(
                span,
                NodeKind::TsTypeOperator,
                (operator as u8),
                NodePayload {
                    ts_type_operator: TsTypeOperatorPayload {
                        type_annotation: TsType((type_annotation).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_parenthesized_type(
            &mut self,
            span: Span,
            type_annotation: TsType<B>,
        ) -> TsParenthesizedType<B> {
            TsParenthesizedType(self.add_node(
                span,
                NodeKind::TsParenthesizedType,
                0,
                NodePayload {
                    ts_parenthesized_type: TsParenthesizedTypePayload {
                        type_annotation: TsType((type_annotation).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_function_type(
            &mut self,
            span: Span,
            type_parameters: Option<TsTypeParameterDeclaration<B>>,
            this_param: Option<TsThisParameter<B>>,
            params: FormalParameters<B>,
            return_type: TsTypeAnnotation<B>,
        ) -> TsFunctionType<B> {
            let _extra_data = [
                ExtraDataUnit {
                    optional_node_id: (this_param)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    node_id: (params).node_id().into_raw(),
                },
                ExtraDataUnit {
                    node_id: (return_type).node_id().into_raw(),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            TsFunctionType(self.add_node(
                span,
                NodeKind::TsFunctionType,
                0,
                NodePayload {
                    ts_function_type: TsFunctionTypePayload {
                        type_parameters:
                            type_parameters.map_or(u32::MAX, |node| node.node_id().index() as u32),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_constructor_type(
            &mut self,
            span: Span,
            type_parameters: Option<TsTypeParameterDeclaration<B>>,
            params: FormalParameters<B>,
            return_type: TsTypeAnnotation<B>,
            r#abstract: bool,
        ) -> TsConstructorType<B> {
            let _extra_data = [
                ExtraDataUnit {
                    node_id: (params).node_id().into_raw(),
                },
                ExtraDataUnit {
                    node_id: (return_type).node_id().into_raw(),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            TsConstructorType(self.add_node(
                span,
                NodeKind::TsConstructorType,
                (r#abstract as u8),
                NodePayload {
                    ts_constructor_type: TsConstructorTypePayload {
                        type_parameters:
                            type_parameters.map_or(u32::MAX, |node| node.node_id().index() as u32),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_type_predicate(
            &mut self,
            span: Span,
            parameter_name: TsTypePredicateName<B>,
            type_annotation: Option<TsTypeAnnotation<B>>,
            asserts: bool,
        ) -> TsTypePredicate<B> {
            TsTypePredicate(self.add_node(
                span,
                NodeKind::TsTypePredicate,
                (asserts as u8),
                NodePayload {
                    ts_type_predicate: TsTypePredicatePayload {
                        parameter_name: TsTypePredicateName((parameter_name).0.into_raw()),
                        type_annotation:
                            type_annotation.map_or(u32::MAX, |node| node.node_id().index() as u32),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_type_literal(
            &mut self,
            span: Span,
            members: SubRange<TsTypeElement<B>>,
        ) -> TsTypeLiteral<B> {
            TsTypeLiteral(self.add_node(
                span,
                NodeKind::TsTypeLiteral,
                0,
                NodePayload {
                    ts_type_literal: TsTypeLiteralPayload {
                        members: (members).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_mapped_type(
            &mut self,
            span: Span,
            key: BindingIdentifier<B>,
            constraint: TsType<B>,
            name_type: Option<TsType<B>>,
            type_annotation: Option<TsType<B>>,
            optional: TsMappedTypeModifier,
            readonly: TsMappedTypeModifier,
        ) -> TsMappedType<B> {
            let _extra_data = [
                ExtraDataUnit {
                    node_id: (constraint).node_id().into_raw(),
                },
                ExtraDataUnit {
                    optional_node_id: (name_type)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    optional_node_id: (type_annotation)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            TsMappedType(self.add_node(
                span,
                NodeKind::TsMappedType,
                (optional as u8) | ((readonly as u8) << 2u8),
                NodePayload {
                    ts_mapped_type: TsMappedTypePayload {
                        key: BindingIdentifier((key).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_property_signature(
            &mut self,
            span: Span,
            key: PropertyKey<B>,
            type_annotation: Option<TsTypeAnnotation<B>>,
            computed: bool,
            optional: bool,
            readonly: bool,
        ) -> TsPropertySignature<B> {
            TsPropertySignature(self.add_node(
                span,
                NodeKind::TsPropertySignature,
                (computed as u8) | ((optional as u8) << 1u8) | ((readonly as u8) << 2u8),
                NodePayload {
                    ts_property_signature: TsPropertySignaturePayload {
                        key: PropertyKey((key).0.into_raw()),
                        type_annotation:
                            type_annotation.map_or(u32::MAX, |node| node.node_id().index() as u32),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_method_signature(
            &mut self,
            span: Span,
            key: PropertyKey<B>,
            type_parameters: Option<TsTypeParameterDeclaration<B>>,
            this_param: Option<TsThisParameter<B>>,
            params: FormalParameters<B>,
            return_type: Option<TsTypeAnnotation<B>>,
            kind: TsMethodSignatureKind,
            computed: bool,
            optional: bool,
        ) -> TsMethodSignature<B> {
            let _extra_data = [
                ExtraDataUnit {
                    optional_node_id: (type_parameters)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    optional_node_id: (this_param)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    node_id: (params).node_id().into_raw(),
                },
                ExtraDataUnit {
                    optional_node_id: (return_type)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            TsMethodSignature(self.add_node(
                span,
                NodeKind::TsMethodSignature,
                (kind as u8) | ((computed as u8) << 2u8) | ((optional as u8) << 3u8),
                NodePayload {
                    ts_method_signature: TsMethodSignaturePayload {
                        key: PropertyKey((key).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_call_signature_declaration(
            &mut self,
            span: Span,
            type_parameters: Option<TsTypeParameterDeclaration<B>>,
            this_param: Option<TsThisParameter<B>>,
            params: FormalParameters<B>,
            return_type: Option<TsTypeAnnotation<B>>,
        ) -> TsCallSignatureDeclaration<B> {
            let _extra_data = [
                ExtraDataUnit {
                    optional_node_id: (this_param)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    node_id: (params).node_id().into_raw(),
                },
                ExtraDataUnit {
                    optional_node_id: (return_type)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            TsCallSignatureDeclaration(self.add_node(
                span,
                NodeKind::TsCallSignatureDeclaration,
                0,
                NodePayload {
                    ts_call_signature_declaration: TsCallSignatureDeclarationPayload {
                        type_parameters:
                            type_parameters.map_or(u32::MAX, |node| node.node_id().index() as u32),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_construct_signature_declaration(
            &mut self,
            span: Span,
            type_parameters: Option<TsTypeParameterDeclaration<B>>,
            params: FormalParameters<B>,
            return_type: Option<TsTypeAnnotation<B>>,
        ) -> TsConstructSignatureDeclaration<B> {
            let _extra_data = [
                ExtraDataUnit {
                    node_id: (params).node_id().into_raw(),
                },
                ExtraDataUnit {
                    optional_node_id: (return_type)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            TsConstructSignatureDeclaration(self.add_node(
                span,
                NodeKind::TsConstructSignatureDeclaration,
                0,
                NodePayload {
                    ts_construct_signature_declaration: TsConstructSignatureDeclarationPayload {
                        type_parameters:
                            type_parameters.map_or(u32::MAX, |node| node.node_id().index() as u32),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_index_signature(
            &mut self,
            span: Span,
            parameters: SubRange<TsIndexSignatureParameter<B>>,
            type_annotation: TsTypeAnnotation<B>,
            readonly: bool,
            r#static: bool,
        ) -> TsIndexSignature<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    sub_range: (parameters).rebrand(),
                })
                .units
            };
            let _extra_data = [_extra_field0[0], _extra_field0[1]];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            TsIndexSignature(self.add_node(
                span,
                NodeKind::TsIndexSignature,
                (readonly as u8) | ((r#static as u8) << 1u8),
                NodePayload {
                    ts_index_signature: TsIndexSignaturePayload {
                        type_annotation: TsTypeAnnotation((type_annotation).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_type_alias_declaration(
            &mut self,
            span: Span,
            id: BindingIdentifier<B>,
            type_parameters: Option<TsTypeParameterDeclaration<B>>,
            type_annotation: TsType<B>,
            declare: bool,
        ) -> TsTypeAliasDeclaration<B> {
            let _extra_data = [
                ExtraDataUnit {
                    optional_node_id: (type_parameters)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    node_id: (type_annotation).node_id().into_raw(),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            TsTypeAliasDeclaration(self.add_node(
                span,
                NodeKind::TsTypeAliasDeclaration,
                (declare as u8),
                NodePayload {
                    ts_type_alias_declaration: TsTypeAliasDeclarationPayload {
                        id: BindingIdentifier((id).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_interface_declaration(
            &mut self,
            span: Span,
            id: BindingIdentifier<B>,
            type_parameters: Option<TsTypeParameterDeclaration<B>>,
            extends: SubRange<TsInterfaceHeritage<B>>,
            body: TsInterfaceBody<B>,
            declare: bool,
        ) -> TsInterfaceDeclaration<B> {
            let _extra_field1 = unsafe {
                (ExtraData {
                    sub_range: (extends).rebrand(),
                })
                .units
            };
            let _extra_data = [
                ExtraDataUnit {
                    optional_node_id: (type_parameters)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                _extra_field1[0],
                _extra_field1[1],
                ExtraDataUnit {
                    node_id: (body).node_id().into_raw(),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            TsInterfaceDeclaration(self.add_node(
                span,
                NodeKind::TsInterfaceDeclaration,
                (declare as u8),
                NodePayload {
                    ts_interface_declaration: TsInterfaceDeclarationPayload {
                        id: BindingIdentifier((id).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_interface_body(
            &mut self,
            span: Span,
            body: SubRange<TsTypeElement<B>>,
        ) -> TsInterfaceBody<B> {
            TsInterfaceBody(self.add_node(
                span,
                NodeKind::TsInterfaceBody,
                0,
                NodePayload {
                    ts_interface_body: TsInterfaceBodyPayload {
                        body: (body).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_interface_heritage(
            &mut self,
            span: Span,
            expression: Expr<B>,
            type_arguments: Option<TsTypeParameterInstantiation<B>>,
        ) -> TsInterfaceHeritage<B> {
            TsInterfaceHeritage(self.add_node(
                span,
                NodeKind::TsInterfaceHeritage,
                0,
                NodePayload {
                    ts_interface_heritage: TsInterfaceHeritagePayload {
                        expression: Expr((expression).0.into_raw()),
                        type_arguments:
                            type_arguments.map_or(u32::MAX, |node| node.node_id().index() as u32),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_class_implements(
            &mut self,
            span: Span,
            expression: Expr<B>,
            type_arguments: Option<TsTypeParameterInstantiation<B>>,
        ) -> TsClassImplements<B> {
            TsClassImplements(self.add_node(
                span,
                NodeKind::TsClassImplements,
                0,
                NodePayload {
                    ts_class_implements: TsClassImplementsPayload {
                        expression: Expr((expression).0.into_raw()),
                        type_arguments:
                            type_arguments.map_or(u32::MAX, |node| node.node_id().index() as u32),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_enum_declaration(
            &mut self,
            span: Span,
            id: BindingIdentifier<B>,
            body: TsEnumBody<B>,
            is_const: bool,
            declare: bool,
        ) -> TsEnumDeclaration<B> {
            TsEnumDeclaration(self.add_node(
                span,
                NodeKind::TsEnumDeclaration,
                (is_const as u8) | ((declare as u8) << 1u8),
                NodePayload {
                    ts_enum_declaration: TsEnumDeclarationPayload {
                        id: BindingIdentifier((id).0.into_raw()),
                        body: TsEnumBody((body).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_enum_body(
            &mut self,
            span: Span,
            members: SubRange<TsEnumMember<B>>,
        ) -> TsEnumBody<B> {
            TsEnumBody(self.add_node(
                span,
                NodeKind::TsEnumBody,
                0,
                NodePayload {
                    ts_enum_body: TsEnumBodyPayload {
                        members: (members).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_enum_member(
            &mut self,
            span: Span,
            id: TsEnumMemberName<B>,
            initializer: Option<Expr<B>>,
            computed: bool,
        ) -> TsEnumMember<B> {
            TsEnumMember(self.add_node(
                span,
                NodeKind::TsEnumMember,
                (computed as u8),
                NodePayload {
                    ts_enum_member: TsEnumMemberPayload {
                        id: TsEnumMemberName((id).0.into_raw()),
                        initializer:
                            initializer.map_or(u32::MAX, |node| node.node_id().index() as u32),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_module_declaration(
            &mut self,
            span: Span,
            id: TsModuleName<B>,
            attributes: Option<TsTypeLiteral<B>>,
            body: Option<TsModuleBody<B>>,
            kind: TsModuleDeclarationKind,
            declare: bool,
        ) -> TsModuleDeclaration<B> {
            let _extra_data = [
                ExtraDataUnit {
                    optional_node_id: (attributes)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                ExtraDataUnit {
                    optional_node_id: (body).map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            TsModuleDeclaration(self.add_node(
                span,
                NodeKind::TsModuleDeclaration,
                (kind as u8) | ((declare as u8) << 1u8),
                NodePayload {
                    ts_module_declaration: TsModuleDeclarationPayload {
                        id: TsModuleName((id).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_module_block(
            &mut self,
            span: Span,
            directives: SubRange<Directive<B>>,
            body: SubRange<Stmt<B>>,
        ) -> TsModuleBlock<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    sub_range: (directives).rebrand(),
                })
                .units
            };
            let _extra_field1 = unsafe {
                (ExtraData {
                    sub_range: (body).rebrand(),
                })
                .units
            };
            let _extra_data = [
                _extra_field0[0],
                _extra_field0[1],
                _extra_field1[0],
                _extra_field1[1],
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            TsModuleBlock(self.add_node(
                span,
                NodeKind::TsModuleBlock,
                0,
                NodePayload {
                    ts_module_block: TsModuleBlockPayload {
                        _pad0: [0; 4usize],
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_global_declaration(
            &mut self,
            span: Span,
            id: IdentifierName<B>,
            body: TsModuleBlock<B>,
            declare: bool,
        ) -> TsGlobalDeclaration<B> {
            TsGlobalDeclaration(self.add_node(
                span,
                NodeKind::TsGlobalDeclaration,
                (declare as u8),
                NodePayload {
                    ts_global_declaration: TsGlobalDeclarationPayload {
                        id: IdentifierName((id).0.into_raw()),
                        body: TsModuleBlock((body).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_parameter_property(
            &mut self,
            span: Span,
            decorators: SubRange<Decorator<B>>,
            parameter: FormalParameter<B>,
            r#override: bool,
            readonly: bool,
            accessibility: Accessibility,
        ) -> TsParameterProperty<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    sub_range: (decorators).rebrand(),
                })
                .units
            };
            let _extra_data = [_extra_field0[0], _extra_field0[1]];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            TsParameterProperty(self.add_node(
                span,
                NodeKind::TsParameterProperty,
                (r#override as u8) | ((readonly as u8) << 1u8) | ((accessibility as u8) << 2u8),
                NodePayload {
                    ts_parameter_property: TsParameterPropertyPayload {
                        parameter: FormalParameter((parameter).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_this_parameter(
            &mut self,
            span: Span,
            type_annotation: Option<TsTypeAnnotation<B>>,
        ) -> TsThisParameter<B> {
            TsThisParameter(self.add_node(
                span,
                NodeKind::TsThisParameter,
                0,
                NodePayload {
                    ts_this_parameter: TsThisParameterPayload {
                        type_annotation:
                            type_annotation.map_or(u32::MAX, |node| node.node_id().index() as u32),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_as_expression(
            &mut self,
            span: Span,
            expression: Expr<B>,
            type_annotation: TsType<B>,
        ) -> TsAsExpression<B> {
            TsAsExpression(self.add_node(
                span,
                NodeKind::TsAsExpression,
                0,
                NodePayload {
                    ts_as_expression: TsAsExpressionPayload {
                        expression: Expr((expression).0.into_raw()),
                        type_annotation: TsType((type_annotation).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_satisfies_expression(
            &mut self,
            span: Span,
            expression: Expr<B>,
            type_annotation: TsType<B>,
        ) -> TsSatisfiesExpression<B> {
            TsSatisfiesExpression(self.add_node(
                span,
                NodeKind::TsSatisfiesExpression,
                0,
                NodePayload {
                    ts_satisfies_expression: TsSatisfiesExpressionPayload {
                        expression: Expr((expression).0.into_raw()),
                        type_annotation: TsType((type_annotation).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_type_assertion(
            &mut self,
            span: Span,
            type_annotation: TsType<B>,
            expression: Expr<B>,
        ) -> TsTypeAssertion<B> {
            TsTypeAssertion(self.add_node(
                span,
                NodeKind::TsTypeAssertion,
                0,
                NodePayload {
                    ts_type_assertion: TsTypeAssertionPayload {
                        type_annotation: TsType((type_annotation).0.into_raw()),
                        expression: Expr((expression).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_non_null_expression(
            &mut self,
            span: Span,
            expression: Expr<B>,
        ) -> TsNonNullExpression<B> {
            TsNonNullExpression(self.add_node(
                span,
                NodeKind::TsNonNullExpression,
                0,
                NodePayload {
                    ts_non_null_expression: TsNonNullExpressionPayload {
                        expression: Expr((expression).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_instantiation_expression(
            &mut self,
            span: Span,
            expression: Expr<B>,
            type_arguments: TsTypeParameterInstantiation<B>,
        ) -> TsInstantiationExpression<B> {
            TsInstantiationExpression(self.add_node(
                span,
                NodeKind::TsInstantiationExpression,
                0,
                NodePayload {
                    ts_instantiation_expression: TsInstantiationExpressionPayload {
                        expression: Expr((expression).0.into_raw()),
                        type_arguments: TsTypeParameterInstantiation((type_arguments).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_export_assignment(
            &mut self,
            span: Span,
            expression: Expr<B>,
        ) -> TsExportAssignment<B> {
            TsExportAssignment(self.add_node(
                span,
                NodeKind::TsExportAssignment,
                0,
                NodePayload {
                    ts_export_assignment: TsExportAssignmentPayload {
                        expression: Expr((expression).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_namespace_export_declaration(
            &mut self,
            span: Span,
            id: IdentifierName<B>,
        ) -> TsNamespaceExportDeclaration<B> {
            TsNamespaceExportDeclaration(self.add_node(
                span,
                NodeKind::TsNamespaceExportDeclaration,
                0,
                NodePayload {
                    ts_namespace_export_declaration: TsNamespaceExportDeclarationPayload {
                        id: IdentifierName((id).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_import_equals_declaration(
            &mut self,
            span: Span,
            id: BindingIdentifier<B>,
            module_reference: TsModuleReference<B>,
            import_kind: ImportOrExportKind,
        ) -> TsImportEqualsDeclaration<B> {
            TsImportEqualsDeclaration(self.add_node(
                span,
                NodeKind::TsImportEqualsDeclaration,
                (import_kind as u8),
                NodePayload {
                    ts_import_equals_declaration: TsImportEqualsDeclarationPayload {
                        id: BindingIdentifier((id).0.into_raw()),
                        module_reference: TsModuleReference((module_reference).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_external_module_reference(
            &mut self,
            span: Span,
            expression: StringLiteral<B>,
        ) -> TsExternalModuleReference<B> {
            TsExternalModuleReference(self.add_node(
                span,
                NodeKind::TsExternalModuleReference,
                0,
                NodePayload {
                    ts_external_module_reference: TsExternalModuleReferencePayload {
                        expression: StringLiteral((expression).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn ts_index_signature_parameter(
            &mut self,
            span: Span,
            name: BindingIdentifier<B>,
            type_annotation: TsTypeAnnotation<B>,
        ) -> TsIndexSignatureParameter<B> {
            TsIndexSignatureParameter(self.add_node(
                span,
                NodeKind::TsIndexSignatureParameter,
                0,
                NodePayload {
                    ts_index_signature_parameter: TsIndexSignatureParameterPayload {
                        name: BindingIdentifier((name).0.into_raw()),
                        type_annotation: TsTypeAnnotation((type_annotation).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn jsx_element(
            &mut self,
            span: Span,
            opening_element: JsxOpeningElement<B>,
            children: SubRange<JsxChild<B>>,
            closing_element: Option<JsxClosingElement<B>>,
        ) -> JsxElement<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    sub_range: (children).rebrand(),
                })
                .units
            };
            let _extra_data = [
                _extra_field0[0],
                _extra_field0[1],
                ExtraDataUnit {
                    optional_node_id: (closing_element)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            JsxElement(self.add_node(
                span,
                NodeKind::JsxElement,
                0,
                NodePayload {
                    jsx_element: JsxElementPayload {
                        opening_element: JsxOpeningElement((opening_element).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn jsx_opening_element(
            &mut self,
            span: Span,
            name: JsxElementName<B>,
            type_arguments: Option<TsTypeParameterInstantiation<B>>,
            attributes: SubRange<JsxAttributeItem<B>>,
            self_closing: bool,
        ) -> JsxOpeningElement<B> {
            let _extra_field1 = unsafe {
                (ExtraData {
                    sub_range: (attributes).rebrand(),
                })
                .units
            };
            let _extra_data = [
                ExtraDataUnit {
                    optional_node_id: (type_arguments)
                        .map_or(u32::MAX, |node| node.node_id().index() as u32),
                },
                _extra_field1[0],
                _extra_field1[1],
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            JsxOpeningElement(self.add_node(
                span,
                NodeKind::JsxOpeningElement,
                (self_closing as u8),
                NodePayload {
                    jsx_opening_element: JsxOpeningElementPayload {
                        name: JsxElementName((name).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn jsx_closing_element(
            &mut self,
            span: Span,
            name: JsxElementName<B>,
        ) -> JsxClosingElement<B> {
            JsxClosingElement(self.add_node(
                span,
                NodeKind::JsxClosingElement,
                0,
                NodePayload {
                    jsx_closing_element: JsxClosingElementPayload {
                        name: JsxElementName((name).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn jsx_fragment(
            &mut self,
            span: Span,
            opening_fragment: JsxOpeningFragment<B>,
            children: SubRange<JsxChild<B>>,
            closing_fragment: JsxClosingFragment<B>,
        ) -> JsxFragment<B> {
            let _extra_field0 = unsafe {
                (ExtraData {
                    sub_range: (children).rebrand(),
                })
                .units
            };
            let _extra_data = [
                _extra_field0[0],
                _extra_field0[1],
                ExtraDataUnit {
                    node_id: (closing_fragment).node_id().into_raw(),
                },
            ];
            let _extra_data_start = self.add_extra_data_slice(&_extra_data);
            JsxFragment(self.add_node(
                span,
                NodeKind::JsxFragment,
                0,
                NodePayload {
                    jsx_fragment: JsxFragmentPayload {
                        opening_fragment: JsxOpeningFragment((opening_fragment).0.into_raw()),
                        extra_data_start: _extra_data_start,
                    },
                },
            ))
        }
        #[inline]
        pub fn jsx_opening_fragment(&mut self, span: Span) -> JsxOpeningFragment<B> {
            JsxOpeningFragment(self.add_node(
                span,
                NodeKind::JsxOpeningFragment,
                0,
                NodePayload { raw: [0; 8] },
            ))
        }
        #[inline]
        pub fn jsx_closing_fragment(&mut self, span: Span) -> JsxClosingFragment<B> {
            JsxClosingFragment(self.add_node(
                span,
                NodeKind::JsxClosingFragment,
                0,
                NodePayload { raw: [0; 8] },
            ))
        }
        #[inline]
        pub fn jsx_identifier(&mut self, span: Span, name: AstUtf8<B>) -> JsxIdentifier<B> {
            JsxIdentifier(self.add_node(
                span,
                NodeKind::JsxIdentifier,
                0,
                NodePayload {
                    jsx_identifier: JsxIdentifierPayload {
                        name: (name).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn jsx_namespaced_name(
            &mut self,
            span: Span,
            namespace: JsxIdentifier<B>,
            name: JsxIdentifier<B>,
        ) -> JsxNamespacedName<B> {
            JsxNamespacedName(self.add_node(
                span,
                NodeKind::JsxNamespacedName,
                0,
                NodePayload {
                    jsx_namespaced_name: JsxNamespacedNamePayload {
                        namespace: JsxIdentifier((namespace).0.into_raw()),
                        name: JsxIdentifier((name).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn jsx_member_expression(
            &mut self,
            span: Span,
            object: JsxMemberExpressionObject<B>,
            property: JsxIdentifier<B>,
        ) -> JsxMemberExpression<B> {
            JsxMemberExpression(self.add_node(
                span,
                NodeKind::JsxMemberExpression,
                0,
                NodePayload {
                    jsx_member_expression: JsxMemberExpressionPayload {
                        object: JsxMemberExpressionObject((object).0.into_raw()),
                        property: JsxIdentifier((property).0.into_raw()),
                    },
                },
            ))
        }
        #[inline]
        pub fn jsx_attribute(
            &mut self,
            span: Span,
            name: JsxAttributeName<B>,
            value: Option<JsxAttributeValue<B>>,
        ) -> JsxAttribute<B> {
            JsxAttribute(self.add_node(
                span,
                NodeKind::JsxAttribute,
                0,
                NodePayload {
                    jsx_attribute: JsxAttributePayload {
                        name: JsxAttributeName((name).0.into_raw()),
                        value: value.map_or(u32::MAX, |node| node.node_id().index() as u32),
                    },
                },
            ))
        }
        #[inline]
        pub fn jsx_spread_attribute(
            &mut self,
            span: Span,
            argument: Expr<B>,
        ) -> JsxSpreadAttribute<B> {
            JsxSpreadAttribute(self.add_node(
                span,
                NodeKind::JsxSpreadAttribute,
                0,
                NodePayload {
                    jsx_spread_attribute: JsxSpreadAttributePayload {
                        argument: Expr((argument).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn jsx_expression_container(
            &mut self,
            span: Span,
            expression: JsxExpression<B>,
        ) -> JsxExpressionContainer<B> {
            JsxExpressionContainer(self.add_node(
                span,
                NodeKind::JsxExpressionContainer,
                0,
                NodePayload {
                    jsx_expression_container: JsxExpressionContainerPayload {
                        expression: JsxExpression((expression).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
        #[inline]
        pub fn jsx_empty_expression(&mut self, span: Span) -> JsxEmptyExpression<B> {
            JsxEmptyExpression(self.add_node(
                span,
                NodeKind::JsxEmptyExpression,
                0,
                NodePayload { raw: [0; 8] },
            ))
        }
        #[inline]
        pub fn jsx_text(&mut self, span: Span, value: AstUtf8<B>) -> JsxText<B> {
            JsxText(self.add_node(
                span,
                NodeKind::JsxText,
                0,
                NodePayload {
                    jsx_text: JsxTextPayload {
                        value: (value).rebrand(),
                    },
                },
            ))
        }
        #[inline]
        pub fn jsx_spread_child(&mut self, span: Span, expression: Expr<B>) -> JsxSpreadChild<B> {
            JsxSpreadChild(self.add_node(
                span,
                NodeKind::JsxSpreadChild,
                0,
                NodePayload {
                    jsx_spread_child: JsxSpreadChildPayload {
                        expression: Expr((expression).0.into_raw()),
                        _pad0: [0; 4usize],
                    },
                },
            ))
        }
    }
}
impl<B> Ast<'_, B> {
    #[inline]
    pub fn stmt_block_statement(&mut self, span: Span, body: SubRange<Stmt<B>>) -> Stmt<B> {
        Stmt::BlockStatement(self.block_statement(span, body))
    }
    #[inline]
    pub fn stmt_break_statement(
        &mut self,
        span: Span,
        label: Option<LabelIdentifier<B>>,
    ) -> Stmt<B> {
        Stmt::BreakStatement(self.break_statement(span, label))
    }
    #[inline]
    pub fn stmt_continue_statement(
        &mut self,
        span: Span,
        label: Option<LabelIdentifier<B>>,
    ) -> Stmt<B> {
        Stmt::ContinueStatement(self.continue_statement(span, label))
    }
    #[inline]
    pub fn stmt_debugger_statement(&mut self, span: Span) -> Stmt<B> {
        Stmt::DebuggerStatement(self.debugger_statement(span))
    }
    #[inline]
    pub fn stmt_do_while_statement(&mut self, span: Span, body: Stmt<B>, test: Expr<B>) -> Stmt<B> {
        Stmt::DoWhileStatement(self.do_while_statement(span, body, test))
    }
    #[inline]
    pub fn stmt_empty_statement(&mut self, span: Span) -> Stmt<B> {
        Stmt::EmptyStatement(self.empty_statement(span))
    }
    #[inline]
    pub fn stmt_expression_statement(&mut self, span: Span, expression: Expr<B>) -> Stmt<B> {
        Stmt::ExpressionStatement(self.expression_statement(span, expression))
    }
    #[inline]
    pub fn stmt_for_in_statement(
        &mut self,
        span: Span,
        left: ForStatementLeft<B>,
        right: Expr<B>,
        body: Stmt<B>,
    ) -> Stmt<B> {
        Stmt::ForInStatement(self.for_in_statement(span, left, right, body))
    }
    #[inline]
    pub fn stmt_for_of_statement(
        &mut self,
        span: Span,
        left: ForStatementLeft<B>,
        right: Expr<B>,
        body: Stmt<B>,
        r#await: bool,
    ) -> Stmt<B> {
        Stmt::ForOfStatement(self.for_of_statement(span, left, right, body, r#await))
    }
    #[inline]
    pub fn stmt_for_statement(
        &mut self,
        span: Span,
        init: Option<ForStatementInit<B>>,
        test: Option<Expr<B>>,
        update: Option<Expr<B>>,
        body: Stmt<B>,
    ) -> Stmt<B> {
        Stmt::ForStatement(self.for_statement(span, init, test, update, body))
    }
    #[inline]
    pub fn stmt_if_statement(
        &mut self,
        span: Span,
        test: Expr<B>,
        consequent: Stmt<B>,
        alternate: Option<Stmt<B>>,
    ) -> Stmt<B> {
        Stmt::IfStatement(self.if_statement(span, test, consequent, alternate))
    }
    #[inline]
    pub fn stmt_labeled_statement(
        &mut self,
        span: Span,
        label: LabelIdentifier<B>,
        body: Stmt<B>,
    ) -> Stmt<B> {
        Stmt::LabeledStatement(self.labeled_statement(span, label, body))
    }
    #[inline]
    pub fn stmt_return_statement(&mut self, span: Span, argument: Option<Expr<B>>) -> Stmt<B> {
        Stmt::ReturnStatement(self.return_statement(span, argument))
    }
    #[inline]
    pub fn stmt_switch_statement(
        &mut self,
        span: Span,
        discriminant: Expr<B>,
        cases: SubRange<SwitchCase<B>>,
    ) -> Stmt<B> {
        Stmt::SwitchStatement(self.switch_statement(span, discriminant, cases))
    }
    #[inline]
    pub fn stmt_throw_statement(&mut self, span: Span, argument: Expr<B>) -> Stmt<B> {
        Stmt::ThrowStatement(self.throw_statement(span, argument))
    }
    #[inline]
    pub fn stmt_try_statement(
        &mut self,
        span: Span,
        block: BlockStatement<B>,
        handler: Option<CatchClause<B>>,
        finalizer: Option<BlockStatement<B>>,
    ) -> Stmt<B> {
        Stmt::TryStatement(self.try_statement(span, block, handler, finalizer))
    }
    #[inline]
    pub fn stmt_while_statement(&mut self, span: Span, test: Expr<B>, body: Stmt<B>) -> Stmt<B> {
        Stmt::WhileStatement(self.while_statement(span, test, body))
    }
    #[inline]
    pub fn stmt_with_statement(&mut self, span: Span, object: Expr<B>, body: Stmt<B>) -> Stmt<B> {
        Stmt::WithStatement(self.with_statement(span, object, body))
    }
    #[inline]
    pub fn stmt_decl_variable_declaration(
        &mut self,
        span: Span,
        kind: VariableKind,
        declarators: SubRange<VariableDeclarator<B>>,
        declare: bool,
    ) -> Stmt<B> {
        Stmt::Declaration(Decl::VariableDeclaration(self.variable_declaration(
            span,
            kind,
            declarators,
            declare,
        )))
    }
    #[inline]
    pub fn stmt_decl_function(
        &mut self,
        span: Span,
        function_type: FunctionType,
        id: Option<BindingIdentifier<B>>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        this_param: Option<TsThisParameter<B>>,
        params: FormalParameters<B>,
        return_type: Option<TsTypeAnnotation<B>>,
        body: FunctionBody<B>,
        generator: bool,
        r#async: bool,
    ) -> Stmt<B> {
        Stmt::Declaration(Decl::Function(self.function(
            span,
            function_type,
            id,
            type_parameters,
            this_param,
            params,
            return_type,
            body,
            generator,
            r#async,
        )))
    }
    #[inline]
    pub fn stmt_decl_class(
        &mut self,
        span: Span,
        class_type: ClassType,
        decorators: SubRange<Decorator<B>>,
        id: Option<BindingIdentifier<B>>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        super_class: Option<Expr<B>>,
        super_type_arguments: Option<TsTypeParameterInstantiation<B>>,
        implements: SubRange<TsClassImplements<B>>,
        body: ClassBody<B>,
        r#abstract: bool,
        declare: bool,
    ) -> Stmt<B> {
        Stmt::Declaration(Decl::Class(self.class(
            span,
            class_type,
            decorators,
            id,
            type_parameters,
            super_class,
            super_type_arguments,
            implements,
            body,
            r#abstract,
            declare,
        )))
    }
    #[inline]
    pub fn stmt_decl_ts_function(
        &mut self,
        span: Span,
        id: Option<BindingIdentifier<B>>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        this_param: Option<TsThisParameter<B>>,
        params: FormalParameters<B>,
        return_type: Option<TsTypeAnnotation<B>>,
        generator: bool,
        r#async: bool,
        declare: bool,
    ) -> Stmt<B> {
        Stmt::Declaration(Decl::TsFunction(self.ts_function(
            span,
            id,
            type_parameters,
            this_param,
            params,
            return_type,
            generator,
            r#async,
            declare,
        )))
    }
    #[inline]
    pub fn stmt_decl_ts_type_alias_declaration(
        &mut self,
        span: Span,
        id: BindingIdentifier<B>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        type_annotation: TsType<B>,
        declare: bool,
    ) -> Stmt<B> {
        Stmt::Declaration(Decl::TsTypeAliasDeclaration(
            self.ts_type_alias_declaration(span, id, type_parameters, type_annotation, declare),
        ))
    }
    #[inline]
    pub fn stmt_decl_ts_interface_declaration(
        &mut self,
        span: Span,
        id: BindingIdentifier<B>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        extends: SubRange<TsInterfaceHeritage<B>>,
        body: TsInterfaceBody<B>,
        declare: bool,
    ) -> Stmt<B> {
        Stmt::Declaration(Decl::TsInterfaceDeclaration(self.ts_interface_declaration(
            span,
            id,
            type_parameters,
            extends,
            body,
            declare,
        )))
    }
    #[inline]
    pub fn stmt_decl_ts_enum_declaration(
        &mut self,
        span: Span,
        id: BindingIdentifier<B>,
        body: TsEnumBody<B>,
        is_const: bool,
        declare: bool,
    ) -> Stmt<B> {
        Stmt::Declaration(Decl::TsEnumDeclaration(
            self.ts_enum_declaration(span, id, body, is_const, declare),
        ))
    }
    #[inline]
    pub fn stmt_decl_ts_module_declaration(
        &mut self,
        span: Span,
        id: TsModuleName<B>,
        attributes: Option<TsTypeLiteral<B>>,
        body: Option<TsModuleBody<B>>,
        kind: TsModuleDeclarationKind,
        declare: bool,
    ) -> Stmt<B> {
        Stmt::Declaration(Decl::TsModuleDeclaration(
            self.ts_module_declaration(span, id, attributes, body, kind, declare),
        ))
    }
    #[inline]
    pub fn stmt_decl_ts_global_declaration(
        &mut self,
        span: Span,
        id: IdentifierName<B>,
        body: TsModuleBlock<B>,
        declare: bool,
    ) -> Stmt<B> {
        Stmt::Declaration(Decl::TsGlobalDeclaration(
            self.ts_global_declaration(span, id, body, declare),
        ))
    }
    #[inline]
    pub fn stmt_decl_ts_import_equals_declaration(
        &mut self,
        span: Span,
        id: BindingIdentifier<B>,
        module_reference: TsModuleReference<B>,
        import_kind: ImportOrExportKind,
    ) -> Stmt<B> {
        Stmt::Declaration(Decl::TsImportEqualsDeclaration(
            self.ts_import_equals_declaration(span, id, module_reference, import_kind),
        ))
    }
    #[inline]
    pub fn stmt_import_declaration(
        &mut self,
        span: Span,
        specifiers: SubRange<ImportDeclarationSpecifier<B>>,
        source: StringLiteral<B>,
        attributes: SubRange<ImportAttribute<B>>,
        phase: Option<ImportPhase>,
        import_kind: ImportOrExportKind,
    ) -> Stmt<B> {
        Stmt::ImportDeclaration(self.import_declaration(
            span,
            specifiers,
            source,
            attributes,
            phase,
            import_kind,
        ))
    }
    #[inline]
    pub fn stmt_export_named_declaration(
        &mut self,
        span: Span,
        declaration: Option<Decl<B>>,
        specifiers: SubRange<ExportSpecifier<B>>,
        source: Option<StringLiteral<B>>,
        attributes: SubRange<ImportAttribute<B>>,
        export_kind: ImportOrExportKind,
    ) -> Stmt<B> {
        Stmt::ExportNamedDeclaration(self.export_named_declaration(
            span,
            declaration,
            specifiers,
            source,
            attributes,
            export_kind,
        ))
    }
    #[inline]
    pub fn stmt_export_default_declaration(
        &mut self,
        span: Span,
        declaration: ExportDefaultDeclarationKind<B>,
    ) -> Stmt<B> {
        Stmt::ExportDefaultDeclaration(self.export_default_declaration(span, declaration))
    }
    #[inline]
    pub fn stmt_export_all_declaration(
        &mut self,
        span: Span,
        exported: Option<ModuleExportName<B>>,
        source: StringLiteral<B>,
        attributes: SubRange<ImportAttribute<B>>,
        export_kind: ImportOrExportKind,
    ) -> Stmt<B> {
        Stmt::ExportAllDeclaration(self.export_all_declaration(
            span,
            exported,
            source,
            attributes,
            export_kind,
        ))
    }
    #[inline]
    pub fn stmt_ts_export_assignment(&mut self, span: Span, expression: Expr<B>) -> Stmt<B> {
        Stmt::TsExportAssignment(self.ts_export_assignment(span, expression))
    }
    #[inline]
    pub fn stmt_ts_namespace_export_declaration(
        &mut self,
        span: Span,
        id: IdentifierName<B>,
    ) -> Stmt<B> {
        Stmt::TsNamespaceExportDeclaration(self.ts_namespace_export_declaration(span, id))
    }
    #[inline]
    pub fn decl_variable_declaration(
        &mut self,
        span: Span,
        kind: VariableKind,
        declarators: SubRange<VariableDeclarator<B>>,
        declare: bool,
    ) -> Decl<B> {
        Decl::VariableDeclaration(self.variable_declaration(span, kind, declarators, declare))
    }
    #[inline]
    pub fn decl_function(
        &mut self,
        span: Span,
        function_type: FunctionType,
        id: Option<BindingIdentifier<B>>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        this_param: Option<TsThisParameter<B>>,
        params: FormalParameters<B>,
        return_type: Option<TsTypeAnnotation<B>>,
        body: FunctionBody<B>,
        generator: bool,
        r#async: bool,
    ) -> Decl<B> {
        Decl::Function(self.function(
            span,
            function_type,
            id,
            type_parameters,
            this_param,
            params,
            return_type,
            body,
            generator,
            r#async,
        ))
    }
    #[inline]
    pub fn decl_class(
        &mut self,
        span: Span,
        class_type: ClassType,
        decorators: SubRange<Decorator<B>>,
        id: Option<BindingIdentifier<B>>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        super_class: Option<Expr<B>>,
        super_type_arguments: Option<TsTypeParameterInstantiation<B>>,
        implements: SubRange<TsClassImplements<B>>,
        body: ClassBody<B>,
        r#abstract: bool,
        declare: bool,
    ) -> Decl<B> {
        Decl::Class(self.class(
            span,
            class_type,
            decorators,
            id,
            type_parameters,
            super_class,
            super_type_arguments,
            implements,
            body,
            r#abstract,
            declare,
        ))
    }
    #[inline]
    pub fn decl_ts_function(
        &mut self,
        span: Span,
        id: Option<BindingIdentifier<B>>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        this_param: Option<TsThisParameter<B>>,
        params: FormalParameters<B>,
        return_type: Option<TsTypeAnnotation<B>>,
        generator: bool,
        r#async: bool,
        declare: bool,
    ) -> Decl<B> {
        Decl::TsFunction(self.ts_function(
            span,
            id,
            type_parameters,
            this_param,
            params,
            return_type,
            generator,
            r#async,
            declare,
        ))
    }
    #[inline]
    pub fn decl_ts_type_alias_declaration(
        &mut self,
        span: Span,
        id: BindingIdentifier<B>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        type_annotation: TsType<B>,
        declare: bool,
    ) -> Decl<B> {
        Decl::TsTypeAliasDeclaration(self.ts_type_alias_declaration(
            span,
            id,
            type_parameters,
            type_annotation,
            declare,
        ))
    }
    #[inline]
    pub fn decl_ts_interface_declaration(
        &mut self,
        span: Span,
        id: BindingIdentifier<B>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        extends: SubRange<TsInterfaceHeritage<B>>,
        body: TsInterfaceBody<B>,
        declare: bool,
    ) -> Decl<B> {
        Decl::TsInterfaceDeclaration(self.ts_interface_declaration(
            span,
            id,
            type_parameters,
            extends,
            body,
            declare,
        ))
    }
    #[inline]
    pub fn decl_ts_enum_declaration(
        &mut self,
        span: Span,
        id: BindingIdentifier<B>,
        body: TsEnumBody<B>,
        is_const: bool,
        declare: bool,
    ) -> Decl<B> {
        Decl::TsEnumDeclaration(self.ts_enum_declaration(span, id, body, is_const, declare))
    }
    #[inline]
    pub fn decl_ts_module_declaration(
        &mut self,
        span: Span,
        id: TsModuleName<B>,
        attributes: Option<TsTypeLiteral<B>>,
        body: Option<TsModuleBody<B>>,
        kind: TsModuleDeclarationKind,
        declare: bool,
    ) -> Decl<B> {
        Decl::TsModuleDeclaration(
            self.ts_module_declaration(span, id, attributes, body, kind, declare),
        )
    }
    #[inline]
    pub fn decl_ts_global_declaration(
        &mut self,
        span: Span,
        id: IdentifierName<B>,
        body: TsModuleBlock<B>,
        declare: bool,
    ) -> Decl<B> {
        Decl::TsGlobalDeclaration(self.ts_global_declaration(span, id, body, declare))
    }
    #[inline]
    pub fn decl_ts_import_equals_declaration(
        &mut self,
        span: Span,
        id: BindingIdentifier<B>,
        module_reference: TsModuleReference<B>,
        import_kind: ImportOrExportKind,
    ) -> Decl<B> {
        Decl::TsImportEqualsDeclaration(self.ts_import_equals_declaration(
            span,
            id,
            module_reference,
            import_kind,
        ))
    }
    #[inline]
    pub fn expr_identifier_reference(&mut self, span: Span, name: AstUtf8<B>) -> Expr<B> {
        Expr::IdentifierReference(self.identifier_reference(span, name))
    }
    #[inline]
    pub fn expr_this_expression(&mut self, span: Span) -> Expr<B> {
        Expr::ThisExpression(self.this_expression(span))
    }
    #[inline]
    pub fn expr_super(&mut self, span: Span) -> Expr<B> {
        Expr::Super(self.super_(span))
    }
    #[inline]
    pub fn expr_meta_property(
        &mut self,
        span: Span,
        meta: IdentifierName<B>,
        property: IdentifierName<B>,
    ) -> Expr<B> {
        Expr::MetaProperty(self.meta_property(span, meta, property))
    }
    #[inline]
    pub fn expr_string_literal(
        &mut self,
        span: Span,
        value: AstWtf8<B>,
        raw: AstUtf8<B>,
    ) -> Expr<B> {
        Expr::StringLiteral(self.string_literal(span, value, raw))
    }
    #[inline]
    pub fn expr_numeric_literal(
        &mut self,
        span: Span,
        value: f64,
        raw: Option<AstUtf8<B>>,
    ) -> Expr<B> {
        Expr::NumericLiteral(self.numeric_literal(span, value, raw))
    }
    #[inline]
    pub fn expr_big_int_literal(&mut self, span: Span, raw: AstUtf8<B>) -> Expr<B> {
        Expr::BigIntLiteral(self.big_int_literal(span, raw))
    }
    #[inline]
    pub fn expr_boolean_literal(&mut self, span: Span, value: bool) -> Expr<B> {
        Expr::BooleanLiteral(self.boolean_literal(span, value))
    }
    #[inline]
    pub fn expr_null_literal(&mut self, span: Span) -> Expr<B> {
        Expr::NullLiteral(self.null_literal(span))
    }
    #[inline]
    pub fn expr_reg_exp_literal(
        &mut self,
        span: Span,
        pattern: AstUtf8<B>,
        flags: AstUtf8<B>,
    ) -> Expr<B> {
        Expr::RegExpLiteral(self.reg_exp_literal(span, pattern, flags))
    }
    #[inline]
    pub fn expr_template_literal(
        &mut self,
        span: Span,
        quasis: SubRange<TemplateElement<B>>,
        expressions: SubRange<Expr<B>>,
    ) -> Expr<B> {
        Expr::TemplateLiteral(self.template_literal(span, quasis, expressions))
    }
    #[inline]
    pub fn expr_binary_expression(
        &mut self,
        span: Span,
        left: Expr<B>,
        right: Expr<B>,
        operator: BinaryOperator,
    ) -> Expr<B> {
        Expr::BinaryExpression(self.binary_expression(span, left, right, operator))
    }
    #[inline]
    pub fn expr_logical_expression(
        &mut self,
        span: Span,
        left: Expr<B>,
        right: Expr<B>,
        operator: LogicalOperator,
    ) -> Expr<B> {
        Expr::LogicalExpression(self.logical_expression(span, left, right, operator))
    }
    #[inline]
    pub fn expr_unary_expression(
        &mut self,
        span: Span,
        argument: Expr<B>,
        operator: UnaryOperator,
    ) -> Expr<B> {
        Expr::UnaryExpression(self.unary_expression(span, argument, operator))
    }
    #[inline]
    pub fn expr_update_expression(
        &mut self,
        span: Span,
        argument: SimpleAssignmentTarget<B>,
        operator: UpdateOperator,
        prefix: bool,
    ) -> Expr<B> {
        Expr::UpdateExpression(self.update_expression(span, argument, operator, prefix))
    }
    #[inline]
    pub fn expr_assignment_expression(
        &mut self,
        span: Span,
        left: AssignmentTarget<B>,
        right: Expr<B>,
        operator: AssignmentOperator,
    ) -> Expr<B> {
        Expr::AssignmentExpression(self.assignment_expression(span, left, right, operator))
    }
    #[inline]
    pub fn expr_conditional_expression(
        &mut self,
        span: Span,
        test: Expr<B>,
        consequent: Expr<B>,
        alternate: Expr<B>,
    ) -> Expr<B> {
        Expr::ConditionalExpression(self.conditional_expression(span, test, consequent, alternate))
    }
    #[inline]
    pub fn expr_sequence_expression(
        &mut self,
        span: Span,
        expressions: SubRange<Expr<B>>,
    ) -> Expr<B> {
        Expr::SequenceExpression(self.sequence_expression(span, expressions))
    }
    #[inline]
    pub fn expr_member_expression(
        &mut self,
        span: Span,
        object: Expr<B>,
        property: PropertyKey<B>,
        computed: bool,
        optional: bool,
    ) -> Expr<B> {
        Expr::MemberExpression(self.member_expression(span, object, property, computed, optional))
    }
    #[inline]
    pub fn expr_call_expression(
        &mut self,
        span: Span,
        callee: Expr<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
        arguments: SubRange<Argument<B>>,
        optional: bool,
        pure: bool,
    ) -> Expr<B> {
        Expr::CallExpression(self.call_expression(
            span,
            callee,
            type_arguments,
            arguments,
            optional,
            pure,
        ))
    }
    #[inline]
    pub fn expr_chain_expression(&mut self, span: Span, expression: Expr<B>) -> Expr<B> {
        Expr::ChainExpression(self.chain_expression(span, expression))
    }
    #[inline]
    pub fn expr_new_expression(
        &mut self,
        span: Span,
        callee: Expr<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
        arguments: SubRange<Argument<B>>,
    ) -> Expr<B> {
        Expr::NewExpression(self.new_expression(span, callee, type_arguments, arguments))
    }
    #[inline]
    pub fn expr_tagged_template_expression(
        &mut self,
        span: Span,
        tag: Expr<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
        quasi: TemplateLiteral<B>,
    ) -> Expr<B> {
        Expr::TaggedTemplateExpression(self.tagged_template_expression(
            span,
            tag,
            type_arguments,
            quasi,
        ))
    }
    #[inline]
    pub fn expr_arrow_function_expression(
        &mut self,
        span: Span,
        expression: bool,
        r#async: bool,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        params: FormalParameters<B>,
        return_type: Option<TsTypeAnnotation<B>>,
        body: ArrowFunctionBody<B>,
    ) -> Expr<B> {
        Expr::ArrowFunctionExpression(self.arrow_function_expression(
            span,
            expression,
            r#async,
            type_parameters,
            params,
            return_type,
            body,
        ))
    }
    #[inline]
    pub fn expr_array_expression(
        &mut self,
        span: Span,
        elements: SubRange<Option<Argument<B>>>,
    ) -> Expr<B> {
        Expr::ArrayExpression(self.array_expression(span, elements))
    }
    #[inline]
    pub fn expr_object_expression(
        &mut self,
        span: Span,
        properties: SubRange<ObjectPropertyKind<B>>,
    ) -> Expr<B> {
        Expr::ObjectExpression(self.object_expression(span, properties))
    }
    #[inline]
    pub fn expr_parenthesized_expression(&mut self, span: Span, expression: Expr<B>) -> Expr<B> {
        Expr::ParenthesizedExpression(self.parenthesized_expression(span, expression))
    }
    #[inline]
    pub fn expr_function(
        &mut self,
        span: Span,
        function_type: FunctionType,
        id: Option<BindingIdentifier<B>>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        this_param: Option<TsThisParameter<B>>,
        params: FormalParameters<B>,
        return_type: Option<TsTypeAnnotation<B>>,
        body: FunctionBody<B>,
        generator: bool,
        r#async: bool,
    ) -> Expr<B> {
        Expr::Function(self.function(
            span,
            function_type,
            id,
            type_parameters,
            this_param,
            params,
            return_type,
            body,
            generator,
            r#async,
        ))
    }
    #[inline]
    pub fn expr_class(
        &mut self,
        span: Span,
        class_type: ClassType,
        decorators: SubRange<Decorator<B>>,
        id: Option<BindingIdentifier<B>>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        super_class: Option<Expr<B>>,
        super_type_arguments: Option<TsTypeParameterInstantiation<B>>,
        implements: SubRange<TsClassImplements<B>>,
        body: ClassBody<B>,
        r#abstract: bool,
        declare: bool,
    ) -> Expr<B> {
        Expr::Class(self.class(
            span,
            class_type,
            decorators,
            id,
            type_parameters,
            super_class,
            super_type_arguments,
            implements,
            body,
            r#abstract,
            declare,
        ))
    }
    #[inline]
    pub fn expr_import_expression(
        &mut self,
        span: Span,
        source: Expr<B>,
        options: Option<Expr<B>>,
        phase: Option<ImportPhase>,
        sync: bool,
    ) -> Expr<B> {
        Expr::ImportExpression(self.import_expression(span, source, options, phase, sync))
    }
    #[inline]
    pub fn expr_await_expression(&mut self, span: Span, argument: Expr<B>) -> Expr<B> {
        Expr::AwaitExpression(self.await_expression(span, argument))
    }
    #[inline]
    pub fn expr_yield_expression(
        &mut self,
        span: Span,
        argument: Option<Expr<B>>,
        delegate: bool,
    ) -> Expr<B> {
        Expr::YieldExpression(self.yield_expression(span, argument, delegate))
    }
    #[inline]
    pub fn expr_private_identifier(&mut self, span: Span, name: AstUtf8<B>) -> Expr<B> {
        Expr::PrivateIdentifier(self.private_identifier(span, name))
    }
    #[inline]
    pub fn expr_ts_as_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_annotation: TsType<B>,
    ) -> Expr<B> {
        Expr::TsAsExpression(self.ts_as_expression(span, expression, type_annotation))
    }
    #[inline]
    pub fn expr_ts_satisfies_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_annotation: TsType<B>,
    ) -> Expr<B> {
        Expr::TsSatisfiesExpression(self.ts_satisfies_expression(span, expression, type_annotation))
    }
    #[inline]
    pub fn expr_ts_type_assertion(
        &mut self,
        span: Span,
        type_annotation: TsType<B>,
        expression: Expr<B>,
    ) -> Expr<B> {
        Expr::TsTypeAssertion(self.ts_type_assertion(span, type_annotation, expression))
    }
    #[inline]
    pub fn expr_ts_non_null_expression(&mut self, span: Span, expression: Expr<B>) -> Expr<B> {
        Expr::TsNonNullExpression(self.ts_non_null_expression(span, expression))
    }
    #[inline]
    pub fn expr_ts_instantiation_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_arguments: TsTypeParameterInstantiation<B>,
    ) -> Expr<B> {
        Expr::TsInstantiationExpression(self.ts_instantiation_expression(
            span,
            expression,
            type_arguments,
        ))
    }
    #[inline]
    pub fn expr_jsx_element(
        &mut self,
        span: Span,
        opening_element: JsxOpeningElement<B>,
        children: SubRange<JsxChild<B>>,
        closing_element: Option<JsxClosingElement<B>>,
    ) -> Expr<B> {
        Expr::JsxElement(self.jsx_element(span, opening_element, children, closing_element))
    }
    #[inline]
    pub fn expr_jsx_fragment(
        &mut self,
        span: Span,
        opening_fragment: JsxOpeningFragment<B>,
        children: SubRange<JsxChild<B>>,
        closing_fragment: JsxClosingFragment<B>,
    ) -> Expr<B> {
        Expr::JsxFragment(self.jsx_fragment(span, opening_fragment, children, closing_fragment))
    }
    #[inline]
    pub fn binding_pattern_binding_identifier(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> BindingPattern<B> {
        BindingPattern::BindingIdentifier(self.binding_identifier(span, name))
    }
    #[inline]
    pub fn binding_pattern_simple_assignment_target_identifier_reference(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> BindingPattern<B> {
        BindingPattern::SimpleAssignmentTarget(SimpleAssignmentTarget::IdentifierReference(
            self.identifier_reference(span, name),
        ))
    }
    #[inline]
    pub fn binding_pattern_simple_assignment_target_member_expression(
        &mut self,
        span: Span,
        object: Expr<B>,
        property: PropertyKey<B>,
        computed: bool,
        optional: bool,
    ) -> BindingPattern<B> {
        BindingPattern::SimpleAssignmentTarget(SimpleAssignmentTarget::MemberExpression(
            self.member_expression(span, object, property, computed, optional),
        ))
    }
    #[inline]
    pub fn binding_pattern_simple_assignment_target_ts_as_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_annotation: TsType<B>,
    ) -> BindingPattern<B> {
        BindingPattern::SimpleAssignmentTarget(SimpleAssignmentTarget::TsAsExpression(
            self.ts_as_expression(span, expression, type_annotation),
        ))
    }
    #[inline]
    pub fn binding_pattern_simple_assignment_target_ts_satisfies_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_annotation: TsType<B>,
    ) -> BindingPattern<B> {
        BindingPattern::SimpleAssignmentTarget(SimpleAssignmentTarget::TsSatisfiesExpression(
            self.ts_satisfies_expression(span, expression, type_annotation),
        ))
    }
    #[inline]
    pub fn binding_pattern_simple_assignment_target_ts_type_assertion(
        &mut self,
        span: Span,
        type_annotation: TsType<B>,
        expression: Expr<B>,
    ) -> BindingPattern<B> {
        BindingPattern::SimpleAssignmentTarget(SimpleAssignmentTarget::TsTypeAssertion(
            self.ts_type_assertion(span, type_annotation, expression),
        ))
    }
    #[inline]
    pub fn binding_pattern_simple_assignment_target_ts_non_null_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
    ) -> BindingPattern<B> {
        BindingPattern::SimpleAssignmentTarget(SimpleAssignmentTarget::TsNonNullExpression(
            self.ts_non_null_expression(span, expression),
        ))
    }
    #[inline]
    pub fn binding_pattern_assignment_pattern(
        &mut self,
        span: Span,
        left: BindingPattern<B>,
        right: Expr<B>,
    ) -> BindingPattern<B> {
        BindingPattern::AssignmentPattern(self.assignment_pattern(span, left, right))
    }
    #[inline]
    pub fn binding_pattern_binding_rest_element(
        &mut self,
        span: Span,
        argument: BindingPattern<B>,
    ) -> BindingPattern<B> {
        BindingPattern::BindingRestElement(self.binding_rest_element(span, argument))
    }
    #[inline]
    pub fn binding_pattern_array_pattern(
        &mut self,
        span: Span,
        elements: SubRange<Option<BindingPattern<B>>>,
        rest: Option<BindingRestElement<B>>,
    ) -> BindingPattern<B> {
        BindingPattern::ArrayPattern(self.array_pattern(span, elements, rest))
    }
    #[inline]
    pub fn binding_pattern_object_pattern(
        &mut self,
        span: Span,
        properties: SubRange<BindingProperty<B>>,
        rest: Option<BindingRestElement<B>>,
    ) -> BindingPattern<B> {
        BindingPattern::ObjectPattern(self.object_pattern(span, properties, rest))
    }
    #[inline]
    pub fn assignment_target_simple_assignment_target_identifier_reference(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> AssignmentTarget<B> {
        AssignmentTarget::SimpleAssignmentTarget(SimpleAssignmentTarget::IdentifierReference(
            self.identifier_reference(span, name),
        ))
    }
    #[inline]
    pub fn assignment_target_simple_assignment_target_member_expression(
        &mut self,
        span: Span,
        object: Expr<B>,
        property: PropertyKey<B>,
        computed: bool,
        optional: bool,
    ) -> AssignmentTarget<B> {
        AssignmentTarget::SimpleAssignmentTarget(SimpleAssignmentTarget::MemberExpression(
            self.member_expression(span, object, property, computed, optional),
        ))
    }
    #[inline]
    pub fn assignment_target_simple_assignment_target_ts_as_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_annotation: TsType<B>,
    ) -> AssignmentTarget<B> {
        AssignmentTarget::SimpleAssignmentTarget(SimpleAssignmentTarget::TsAsExpression(
            self.ts_as_expression(span, expression, type_annotation),
        ))
    }
    #[inline]
    pub fn assignment_target_simple_assignment_target_ts_satisfies_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_annotation: TsType<B>,
    ) -> AssignmentTarget<B> {
        AssignmentTarget::SimpleAssignmentTarget(SimpleAssignmentTarget::TsSatisfiesExpression(
            self.ts_satisfies_expression(span, expression, type_annotation),
        ))
    }
    #[inline]
    pub fn assignment_target_simple_assignment_target_ts_type_assertion(
        &mut self,
        span: Span,
        type_annotation: TsType<B>,
        expression: Expr<B>,
    ) -> AssignmentTarget<B> {
        AssignmentTarget::SimpleAssignmentTarget(SimpleAssignmentTarget::TsTypeAssertion(
            self.ts_type_assertion(span, type_annotation, expression),
        ))
    }
    #[inline]
    pub fn assignment_target_simple_assignment_target_ts_non_null_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
    ) -> AssignmentTarget<B> {
        AssignmentTarget::SimpleAssignmentTarget(SimpleAssignmentTarget::TsNonNullExpression(
            self.ts_non_null_expression(span, expression),
        ))
    }
    #[inline]
    pub fn assignment_target_array_pattern(
        &mut self,
        span: Span,
        elements: SubRange<Option<BindingPattern<B>>>,
        rest: Option<BindingRestElement<B>>,
    ) -> AssignmentTarget<B> {
        AssignmentTarget::ArrayAssignmentTarget(self.array_pattern(span, elements, rest))
    }
    #[inline]
    pub fn assignment_target_object_pattern(
        &mut self,
        span: Span,
        properties: SubRange<BindingProperty<B>>,
        rest: Option<BindingRestElement<B>>,
    ) -> AssignmentTarget<B> {
        AssignmentTarget::ObjectAssignmentTarget(self.object_pattern(span, properties, rest))
    }
    #[inline]
    pub fn simple_assignment_target_identifier_reference(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> SimpleAssignmentTarget<B> {
        SimpleAssignmentTarget::IdentifierReference(self.identifier_reference(span, name))
    }
    #[inline]
    pub fn simple_assignment_target_member_expression(
        &mut self,
        span: Span,
        object: Expr<B>,
        property: PropertyKey<B>,
        computed: bool,
        optional: bool,
    ) -> SimpleAssignmentTarget<B> {
        SimpleAssignmentTarget::MemberExpression(
            self.member_expression(span, object, property, computed, optional),
        )
    }
    #[inline]
    pub fn simple_assignment_target_ts_as_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_annotation: TsType<B>,
    ) -> SimpleAssignmentTarget<B> {
        SimpleAssignmentTarget::TsAsExpression(self.ts_as_expression(
            span,
            expression,
            type_annotation,
        ))
    }
    #[inline]
    pub fn simple_assignment_target_ts_satisfies_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_annotation: TsType<B>,
    ) -> SimpleAssignmentTarget<B> {
        SimpleAssignmentTarget::TsSatisfiesExpression(self.ts_satisfies_expression(
            span,
            expression,
            type_annotation,
        ))
    }
    #[inline]
    pub fn simple_assignment_target_ts_type_assertion(
        &mut self,
        span: Span,
        type_annotation: TsType<B>,
        expression: Expr<B>,
    ) -> SimpleAssignmentTarget<B> {
        SimpleAssignmentTarget::TsTypeAssertion(self.ts_type_assertion(
            span,
            type_annotation,
            expression,
        ))
    }
    #[inline]
    pub fn simple_assignment_target_ts_non_null_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
    ) -> SimpleAssignmentTarget<B> {
        SimpleAssignmentTarget::TsNonNullExpression(self.ts_non_null_expression(span, expression))
    }
    #[inline]
    pub fn property_key_identifier_name(&mut self, span: Span, name: AstUtf8<B>) -> PropertyKey<B> {
        PropertyKey::IdentifierName(self.identifier_name(span, name))
    }
    #[inline]
    pub fn property_key_expr_identifier_reference(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::IdentifierReference(
            self.identifier_reference(span, name),
        ))
    }
    #[inline]
    pub fn property_key_expr_this_expression(&mut self, span: Span) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::ThisExpression(self.this_expression(span)))
    }
    #[inline]
    pub fn property_key_expr_super(&mut self, span: Span) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::Super(self.super_(span)))
    }
    #[inline]
    pub fn property_key_expr_meta_property(
        &mut self,
        span: Span,
        meta: IdentifierName<B>,
        property: IdentifierName<B>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::MetaProperty(self.meta_property(span, meta, property)))
    }
    #[inline]
    pub fn property_key_expr_string_literal(
        &mut self,
        span: Span,
        value: AstWtf8<B>,
        raw: AstUtf8<B>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::StringLiteral(self.string_literal(span, value, raw)))
    }
    #[inline]
    pub fn property_key_expr_numeric_literal(
        &mut self,
        span: Span,
        value: f64,
        raw: Option<AstUtf8<B>>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::NumericLiteral(self.numeric_literal(span, value, raw)))
    }
    #[inline]
    pub fn property_key_expr_big_int_literal(
        &mut self,
        span: Span,
        raw: AstUtf8<B>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::BigIntLiteral(self.big_int_literal(span, raw)))
    }
    #[inline]
    pub fn property_key_expr_boolean_literal(&mut self, span: Span, value: bool) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::BooleanLiteral(self.boolean_literal(span, value)))
    }
    #[inline]
    pub fn property_key_expr_null_literal(&mut self, span: Span) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::NullLiteral(self.null_literal(span)))
    }
    #[inline]
    pub fn property_key_expr_reg_exp_literal(
        &mut self,
        span: Span,
        pattern: AstUtf8<B>,
        flags: AstUtf8<B>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::RegExpLiteral(
            self.reg_exp_literal(span, pattern, flags),
        ))
    }
    #[inline]
    pub fn property_key_expr_template_literal(
        &mut self,
        span: Span,
        quasis: SubRange<TemplateElement<B>>,
        expressions: SubRange<Expr<B>>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::TemplateLiteral(self.template_literal(
            span,
            quasis,
            expressions,
        )))
    }
    #[inline]
    pub fn property_key_expr_binary_expression(
        &mut self,
        span: Span,
        left: Expr<B>,
        right: Expr<B>,
        operator: BinaryOperator,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::BinaryExpression(
            self.binary_expression(span, left, right, operator),
        ))
    }
    #[inline]
    pub fn property_key_expr_logical_expression(
        &mut self,
        span: Span,
        left: Expr<B>,
        right: Expr<B>,
        operator: LogicalOperator,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::LogicalExpression(
            self.logical_expression(span, left, right, operator),
        ))
    }
    #[inline]
    pub fn property_key_expr_unary_expression(
        &mut self,
        span: Span,
        argument: Expr<B>,
        operator: UnaryOperator,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::UnaryExpression(
            self.unary_expression(span, argument, operator),
        ))
    }
    #[inline]
    pub fn property_key_expr_update_expression(
        &mut self,
        span: Span,
        argument: SimpleAssignmentTarget<B>,
        operator: UpdateOperator,
        prefix: bool,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::UpdateExpression(
            self.update_expression(span, argument, operator, prefix),
        ))
    }
    #[inline]
    pub fn property_key_expr_assignment_expression(
        &mut self,
        span: Span,
        left: AssignmentTarget<B>,
        right: Expr<B>,
        operator: AssignmentOperator,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::AssignmentExpression(
            self.assignment_expression(span, left, right, operator),
        ))
    }
    #[inline]
    pub fn property_key_expr_conditional_expression(
        &mut self,
        span: Span,
        test: Expr<B>,
        consequent: Expr<B>,
        alternate: Expr<B>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::ConditionalExpression(
            self.conditional_expression(span, test, consequent, alternate),
        ))
    }
    #[inline]
    pub fn property_key_expr_sequence_expression(
        &mut self,
        span: Span,
        expressions: SubRange<Expr<B>>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::SequenceExpression(
            self.sequence_expression(span, expressions),
        ))
    }
    #[inline]
    pub fn property_key_expr_member_expression(
        &mut self,
        span: Span,
        object: Expr<B>,
        property: PropertyKey<B>,
        computed: bool,
        optional: bool,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::MemberExpression(
            self.member_expression(span, object, property, computed, optional),
        ))
    }
    #[inline]
    pub fn property_key_expr_call_expression(
        &mut self,
        span: Span,
        callee: Expr<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
        arguments: SubRange<Argument<B>>,
        optional: bool,
        pure: bool,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::CallExpression(self.call_expression(
            span,
            callee,
            type_arguments,
            arguments,
            optional,
            pure,
        )))
    }
    #[inline]
    pub fn property_key_expr_chain_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::ChainExpression(
            self.chain_expression(span, expression),
        ))
    }
    #[inline]
    pub fn property_key_expr_new_expression(
        &mut self,
        span: Span,
        callee: Expr<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
        arguments: SubRange<Argument<B>>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::NewExpression(self.new_expression(
            span,
            callee,
            type_arguments,
            arguments,
        )))
    }
    #[inline]
    pub fn property_key_expr_tagged_template_expression(
        &mut self,
        span: Span,
        tag: Expr<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
        quasi: TemplateLiteral<B>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::TaggedTemplateExpression(
            self.tagged_template_expression(span, tag, type_arguments, quasi),
        ))
    }
    #[inline]
    pub fn property_key_expr_arrow_function_expression(
        &mut self,
        span: Span,
        expression: bool,
        r#async: bool,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        params: FormalParameters<B>,
        return_type: Option<TsTypeAnnotation<B>>,
        body: ArrowFunctionBody<B>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::ArrowFunctionExpression(
            self.arrow_function_expression(
                span,
                expression,
                r#async,
                type_parameters,
                params,
                return_type,
                body,
            ),
        ))
    }
    #[inline]
    pub fn property_key_expr_array_expression(
        &mut self,
        span: Span,
        elements: SubRange<Option<Argument<B>>>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::ArrayExpression(self.array_expression(span, elements)))
    }
    #[inline]
    pub fn property_key_expr_object_expression(
        &mut self,
        span: Span,
        properties: SubRange<ObjectPropertyKind<B>>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::ObjectExpression(
            self.object_expression(span, properties),
        ))
    }
    #[inline]
    pub fn property_key_expr_parenthesized_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::ParenthesizedExpression(
            self.parenthesized_expression(span, expression),
        ))
    }
    #[inline]
    pub fn property_key_expr_function(
        &mut self,
        span: Span,
        function_type: FunctionType,
        id: Option<BindingIdentifier<B>>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        this_param: Option<TsThisParameter<B>>,
        params: FormalParameters<B>,
        return_type: Option<TsTypeAnnotation<B>>,
        body: FunctionBody<B>,
        generator: bool,
        r#async: bool,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::Function(self.function(
            span,
            function_type,
            id,
            type_parameters,
            this_param,
            params,
            return_type,
            body,
            generator,
            r#async,
        )))
    }
    #[inline]
    pub fn property_key_expr_class(
        &mut self,
        span: Span,
        class_type: ClassType,
        decorators: SubRange<Decorator<B>>,
        id: Option<BindingIdentifier<B>>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        super_class: Option<Expr<B>>,
        super_type_arguments: Option<TsTypeParameterInstantiation<B>>,
        implements: SubRange<TsClassImplements<B>>,
        body: ClassBody<B>,
        r#abstract: bool,
        declare: bool,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::Class(self.class(
            span,
            class_type,
            decorators,
            id,
            type_parameters,
            super_class,
            super_type_arguments,
            implements,
            body,
            r#abstract,
            declare,
        )))
    }
    #[inline]
    pub fn property_key_expr_import_expression(
        &mut self,
        span: Span,
        source: Expr<B>,
        options: Option<Expr<B>>,
        phase: Option<ImportPhase>,
        sync: bool,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::ImportExpression(
            self.import_expression(span, source, options, phase, sync),
        ))
    }
    #[inline]
    pub fn property_key_expr_await_expression(
        &mut self,
        span: Span,
        argument: Expr<B>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::AwaitExpression(self.await_expression(span, argument)))
    }
    #[inline]
    pub fn property_key_expr_yield_expression(
        &mut self,
        span: Span,
        argument: Option<Expr<B>>,
        delegate: bool,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::YieldExpression(
            self.yield_expression(span, argument, delegate),
        ))
    }
    #[inline]
    pub fn property_key_expr_private_identifier(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::PrivateIdentifier(self.private_identifier(span, name)))
    }
    #[inline]
    pub fn property_key_expr_ts_as_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_annotation: TsType<B>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::TsAsExpression(self.ts_as_expression(
            span,
            expression,
            type_annotation,
        )))
    }
    #[inline]
    pub fn property_key_expr_ts_satisfies_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_annotation: TsType<B>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::TsSatisfiesExpression(self.ts_satisfies_expression(
            span,
            expression,
            type_annotation,
        )))
    }
    #[inline]
    pub fn property_key_expr_ts_type_assertion(
        &mut self,
        span: Span,
        type_annotation: TsType<B>,
        expression: Expr<B>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::TsTypeAssertion(self.ts_type_assertion(
            span,
            type_annotation,
            expression,
        )))
    }
    #[inline]
    pub fn property_key_expr_ts_non_null_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::TsNonNullExpression(
            self.ts_non_null_expression(span, expression),
        ))
    }
    #[inline]
    pub fn property_key_expr_ts_instantiation_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_arguments: TsTypeParameterInstantiation<B>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::TsInstantiationExpression(
            self.ts_instantiation_expression(span, expression, type_arguments),
        ))
    }
    #[inline]
    pub fn property_key_expr_jsx_element(
        &mut self,
        span: Span,
        opening_element: JsxOpeningElement<B>,
        children: SubRange<JsxChild<B>>,
        closing_element: Option<JsxClosingElement<B>>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::JsxElement(self.jsx_element(
            span,
            opening_element,
            children,
            closing_element,
        )))
    }
    #[inline]
    pub fn property_key_expr_jsx_fragment(
        &mut self,
        span: Span,
        opening_fragment: JsxOpeningFragment<B>,
        children: SubRange<JsxChild<B>>,
        closing_fragment: JsxClosingFragment<B>,
    ) -> PropertyKey<B> {
        PropertyKey::Expr(Expr::JsxFragment(self.jsx_fragment(
            span,
            opening_fragment,
            children,
            closing_fragment,
        )))
    }
    #[inline]
    pub fn module_export_name_identifier_name(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> ModuleExportName<B> {
        ModuleExportName::IdentifierName(self.identifier_name(span, name))
    }
    #[inline]
    pub fn module_export_name_string_literal(
        &mut self,
        span: Span,
        value: AstWtf8<B>,
        raw: AstUtf8<B>,
    ) -> ModuleExportName<B> {
        ModuleExportName::StringLiteral(self.string_literal(span, value, raw))
    }
    #[inline]
    pub fn argument_expr_identifier_reference(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> Argument<B> {
        Argument::Expr(Expr::IdentifierReference(
            self.identifier_reference(span, name),
        ))
    }
    #[inline]
    pub fn argument_expr_this_expression(&mut self, span: Span) -> Argument<B> {
        Argument::Expr(Expr::ThisExpression(self.this_expression(span)))
    }
    #[inline]
    pub fn argument_expr_super(&mut self, span: Span) -> Argument<B> {
        Argument::Expr(Expr::Super(self.super_(span)))
    }
    #[inline]
    pub fn argument_expr_meta_property(
        &mut self,
        span: Span,
        meta: IdentifierName<B>,
        property: IdentifierName<B>,
    ) -> Argument<B> {
        Argument::Expr(Expr::MetaProperty(self.meta_property(span, meta, property)))
    }
    #[inline]
    pub fn argument_expr_string_literal(
        &mut self,
        span: Span,
        value: AstWtf8<B>,
        raw: AstUtf8<B>,
    ) -> Argument<B> {
        Argument::Expr(Expr::StringLiteral(self.string_literal(span, value, raw)))
    }
    #[inline]
    pub fn argument_expr_numeric_literal(
        &mut self,
        span: Span,
        value: f64,
        raw: Option<AstUtf8<B>>,
    ) -> Argument<B> {
        Argument::Expr(Expr::NumericLiteral(self.numeric_literal(span, value, raw)))
    }
    #[inline]
    pub fn argument_expr_big_int_literal(&mut self, span: Span, raw: AstUtf8<B>) -> Argument<B> {
        Argument::Expr(Expr::BigIntLiteral(self.big_int_literal(span, raw)))
    }
    #[inline]
    pub fn argument_expr_boolean_literal(&mut self, span: Span, value: bool) -> Argument<B> {
        Argument::Expr(Expr::BooleanLiteral(self.boolean_literal(span, value)))
    }
    #[inline]
    pub fn argument_expr_null_literal(&mut self, span: Span) -> Argument<B> {
        Argument::Expr(Expr::NullLiteral(self.null_literal(span)))
    }
    #[inline]
    pub fn argument_expr_reg_exp_literal(
        &mut self,
        span: Span,
        pattern: AstUtf8<B>,
        flags: AstUtf8<B>,
    ) -> Argument<B> {
        Argument::Expr(Expr::RegExpLiteral(
            self.reg_exp_literal(span, pattern, flags),
        ))
    }
    #[inline]
    pub fn argument_expr_template_literal(
        &mut self,
        span: Span,
        quasis: SubRange<TemplateElement<B>>,
        expressions: SubRange<Expr<B>>,
    ) -> Argument<B> {
        Argument::Expr(Expr::TemplateLiteral(self.template_literal(
            span,
            quasis,
            expressions,
        )))
    }
    #[inline]
    pub fn argument_expr_binary_expression(
        &mut self,
        span: Span,
        left: Expr<B>,
        right: Expr<B>,
        operator: BinaryOperator,
    ) -> Argument<B> {
        Argument::Expr(Expr::BinaryExpression(
            self.binary_expression(span, left, right, operator),
        ))
    }
    #[inline]
    pub fn argument_expr_logical_expression(
        &mut self,
        span: Span,
        left: Expr<B>,
        right: Expr<B>,
        operator: LogicalOperator,
    ) -> Argument<B> {
        Argument::Expr(Expr::LogicalExpression(
            self.logical_expression(span, left, right, operator),
        ))
    }
    #[inline]
    pub fn argument_expr_unary_expression(
        &mut self,
        span: Span,
        argument: Expr<B>,
        operator: UnaryOperator,
    ) -> Argument<B> {
        Argument::Expr(Expr::UnaryExpression(
            self.unary_expression(span, argument, operator),
        ))
    }
    #[inline]
    pub fn argument_expr_update_expression(
        &mut self,
        span: Span,
        argument: SimpleAssignmentTarget<B>,
        operator: UpdateOperator,
        prefix: bool,
    ) -> Argument<B> {
        Argument::Expr(Expr::UpdateExpression(
            self.update_expression(span, argument, operator, prefix),
        ))
    }
    #[inline]
    pub fn argument_expr_assignment_expression(
        &mut self,
        span: Span,
        left: AssignmentTarget<B>,
        right: Expr<B>,
        operator: AssignmentOperator,
    ) -> Argument<B> {
        Argument::Expr(Expr::AssignmentExpression(
            self.assignment_expression(span, left, right, operator),
        ))
    }
    #[inline]
    pub fn argument_expr_conditional_expression(
        &mut self,
        span: Span,
        test: Expr<B>,
        consequent: Expr<B>,
        alternate: Expr<B>,
    ) -> Argument<B> {
        Argument::Expr(Expr::ConditionalExpression(
            self.conditional_expression(span, test, consequent, alternate),
        ))
    }
    #[inline]
    pub fn argument_expr_sequence_expression(
        &mut self,
        span: Span,
        expressions: SubRange<Expr<B>>,
    ) -> Argument<B> {
        Argument::Expr(Expr::SequenceExpression(
            self.sequence_expression(span, expressions),
        ))
    }
    #[inline]
    pub fn argument_expr_member_expression(
        &mut self,
        span: Span,
        object: Expr<B>,
        property: PropertyKey<B>,
        computed: bool,
        optional: bool,
    ) -> Argument<B> {
        Argument::Expr(Expr::MemberExpression(
            self.member_expression(span, object, property, computed, optional),
        ))
    }
    #[inline]
    pub fn argument_expr_call_expression(
        &mut self,
        span: Span,
        callee: Expr<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
        arguments: SubRange<Argument<B>>,
        optional: bool,
        pure: bool,
    ) -> Argument<B> {
        Argument::Expr(Expr::CallExpression(self.call_expression(
            span,
            callee,
            type_arguments,
            arguments,
            optional,
            pure,
        )))
    }
    #[inline]
    pub fn argument_expr_chain_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
    ) -> Argument<B> {
        Argument::Expr(Expr::ChainExpression(
            self.chain_expression(span, expression),
        ))
    }
    #[inline]
    pub fn argument_expr_new_expression(
        &mut self,
        span: Span,
        callee: Expr<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
        arguments: SubRange<Argument<B>>,
    ) -> Argument<B> {
        Argument::Expr(Expr::NewExpression(self.new_expression(
            span,
            callee,
            type_arguments,
            arguments,
        )))
    }
    #[inline]
    pub fn argument_expr_tagged_template_expression(
        &mut self,
        span: Span,
        tag: Expr<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
        quasi: TemplateLiteral<B>,
    ) -> Argument<B> {
        Argument::Expr(Expr::TaggedTemplateExpression(
            self.tagged_template_expression(span, tag, type_arguments, quasi),
        ))
    }
    #[inline]
    pub fn argument_expr_arrow_function_expression(
        &mut self,
        span: Span,
        expression: bool,
        r#async: bool,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        params: FormalParameters<B>,
        return_type: Option<TsTypeAnnotation<B>>,
        body: ArrowFunctionBody<B>,
    ) -> Argument<B> {
        Argument::Expr(Expr::ArrowFunctionExpression(
            self.arrow_function_expression(
                span,
                expression,
                r#async,
                type_parameters,
                params,
                return_type,
                body,
            ),
        ))
    }
    #[inline]
    pub fn argument_expr_array_expression(
        &mut self,
        span: Span,
        elements: SubRange<Option<Argument<B>>>,
    ) -> Argument<B> {
        Argument::Expr(Expr::ArrayExpression(self.array_expression(span, elements)))
    }
    #[inline]
    pub fn argument_expr_object_expression(
        &mut self,
        span: Span,
        properties: SubRange<ObjectPropertyKind<B>>,
    ) -> Argument<B> {
        Argument::Expr(Expr::ObjectExpression(
            self.object_expression(span, properties),
        ))
    }
    #[inline]
    pub fn argument_expr_parenthesized_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
    ) -> Argument<B> {
        Argument::Expr(Expr::ParenthesizedExpression(
            self.parenthesized_expression(span, expression),
        ))
    }
    #[inline]
    pub fn argument_expr_function(
        &mut self,
        span: Span,
        function_type: FunctionType,
        id: Option<BindingIdentifier<B>>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        this_param: Option<TsThisParameter<B>>,
        params: FormalParameters<B>,
        return_type: Option<TsTypeAnnotation<B>>,
        body: FunctionBody<B>,
        generator: bool,
        r#async: bool,
    ) -> Argument<B> {
        Argument::Expr(Expr::Function(self.function(
            span,
            function_type,
            id,
            type_parameters,
            this_param,
            params,
            return_type,
            body,
            generator,
            r#async,
        )))
    }
    #[inline]
    pub fn argument_expr_class(
        &mut self,
        span: Span,
        class_type: ClassType,
        decorators: SubRange<Decorator<B>>,
        id: Option<BindingIdentifier<B>>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        super_class: Option<Expr<B>>,
        super_type_arguments: Option<TsTypeParameterInstantiation<B>>,
        implements: SubRange<TsClassImplements<B>>,
        body: ClassBody<B>,
        r#abstract: bool,
        declare: bool,
    ) -> Argument<B> {
        Argument::Expr(Expr::Class(self.class(
            span,
            class_type,
            decorators,
            id,
            type_parameters,
            super_class,
            super_type_arguments,
            implements,
            body,
            r#abstract,
            declare,
        )))
    }
    #[inline]
    pub fn argument_expr_import_expression(
        &mut self,
        span: Span,
        source: Expr<B>,
        options: Option<Expr<B>>,
        phase: Option<ImportPhase>,
        sync: bool,
    ) -> Argument<B> {
        Argument::Expr(Expr::ImportExpression(
            self.import_expression(span, source, options, phase, sync),
        ))
    }
    #[inline]
    pub fn argument_expr_await_expression(&mut self, span: Span, argument: Expr<B>) -> Argument<B> {
        Argument::Expr(Expr::AwaitExpression(self.await_expression(span, argument)))
    }
    #[inline]
    pub fn argument_expr_yield_expression(
        &mut self,
        span: Span,
        argument: Option<Expr<B>>,
        delegate: bool,
    ) -> Argument<B> {
        Argument::Expr(Expr::YieldExpression(
            self.yield_expression(span, argument, delegate),
        ))
    }
    #[inline]
    pub fn argument_expr_private_identifier(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> Argument<B> {
        Argument::Expr(Expr::PrivateIdentifier(self.private_identifier(span, name)))
    }
    #[inline]
    pub fn argument_expr_ts_as_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_annotation: TsType<B>,
    ) -> Argument<B> {
        Argument::Expr(Expr::TsAsExpression(self.ts_as_expression(
            span,
            expression,
            type_annotation,
        )))
    }
    #[inline]
    pub fn argument_expr_ts_satisfies_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_annotation: TsType<B>,
    ) -> Argument<B> {
        Argument::Expr(Expr::TsSatisfiesExpression(self.ts_satisfies_expression(
            span,
            expression,
            type_annotation,
        )))
    }
    #[inline]
    pub fn argument_expr_ts_type_assertion(
        &mut self,
        span: Span,
        type_annotation: TsType<B>,
        expression: Expr<B>,
    ) -> Argument<B> {
        Argument::Expr(Expr::TsTypeAssertion(self.ts_type_assertion(
            span,
            type_annotation,
            expression,
        )))
    }
    #[inline]
    pub fn argument_expr_ts_non_null_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
    ) -> Argument<B> {
        Argument::Expr(Expr::TsNonNullExpression(
            self.ts_non_null_expression(span, expression),
        ))
    }
    #[inline]
    pub fn argument_expr_ts_instantiation_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_arguments: TsTypeParameterInstantiation<B>,
    ) -> Argument<B> {
        Argument::Expr(Expr::TsInstantiationExpression(
            self.ts_instantiation_expression(span, expression, type_arguments),
        ))
    }
    #[inline]
    pub fn argument_expr_jsx_element(
        &mut self,
        span: Span,
        opening_element: JsxOpeningElement<B>,
        children: SubRange<JsxChild<B>>,
        closing_element: Option<JsxClosingElement<B>>,
    ) -> Argument<B> {
        Argument::Expr(Expr::JsxElement(self.jsx_element(
            span,
            opening_element,
            children,
            closing_element,
        )))
    }
    #[inline]
    pub fn argument_expr_jsx_fragment(
        &mut self,
        span: Span,
        opening_fragment: JsxOpeningFragment<B>,
        children: SubRange<JsxChild<B>>,
        closing_fragment: JsxClosingFragment<B>,
    ) -> Argument<B> {
        Argument::Expr(Expr::JsxFragment(self.jsx_fragment(
            span,
            opening_fragment,
            children,
            closing_fragment,
        )))
    }
    #[inline]
    pub fn argument_spread_element(&mut self, span: Span, argument: Expr<B>) -> Argument<B> {
        Argument::SpreadElement(self.spread_element(span, argument))
    }
    #[inline]
    pub fn object_property_kind_object_property(
        &mut self,
        span: Span,
        key: PropertyKey<B>,
        value: Expr<B>,
        kind: PropertyKind,
        method: bool,
        shorthand: bool,
        computed: bool,
    ) -> ObjectPropertyKind<B> {
        ObjectPropertyKind::ObjectProperty(
            self.object_property(span, key, value, kind, method, shorthand, computed),
        )
    }
    #[inline]
    pub fn object_property_kind_spread_element(
        &mut self,
        span: Span,
        argument: Expr<B>,
    ) -> ObjectPropertyKind<B> {
        ObjectPropertyKind::SpreadElement(self.spread_element(span, argument))
    }
    #[inline]
    pub fn for_statement_init_variable_declaration(
        &mut self,
        span: Span,
        kind: VariableKind,
        declarators: SubRange<VariableDeclarator<B>>,
        declare: bool,
    ) -> ForStatementInit<B> {
        ForStatementInit::VariableDeclaration(self.variable_declaration(
            span,
            kind,
            declarators,
            declare,
        ))
    }
    #[inline]
    pub fn for_statement_init_expr_identifier_reference(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::IdentifierReference(
            self.identifier_reference(span, name),
        ))
    }
    #[inline]
    pub fn for_statement_init_expr_this_expression(&mut self, span: Span) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::ThisExpression(self.this_expression(span)))
    }
    #[inline]
    pub fn for_statement_init_expr_super(&mut self, span: Span) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::Super(self.super_(span)))
    }
    #[inline]
    pub fn for_statement_init_expr_meta_property(
        &mut self,
        span: Span,
        meta: IdentifierName<B>,
        property: IdentifierName<B>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::MetaProperty(self.meta_property(span, meta, property)))
    }
    #[inline]
    pub fn for_statement_init_expr_string_literal(
        &mut self,
        span: Span,
        value: AstWtf8<B>,
        raw: AstUtf8<B>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::StringLiteral(self.string_literal(span, value, raw)))
    }
    #[inline]
    pub fn for_statement_init_expr_numeric_literal(
        &mut self,
        span: Span,
        value: f64,
        raw: Option<AstUtf8<B>>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::NumericLiteral(self.numeric_literal(span, value, raw)))
    }
    #[inline]
    pub fn for_statement_init_expr_big_int_literal(
        &mut self,
        span: Span,
        raw: AstUtf8<B>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::BigIntLiteral(self.big_int_literal(span, raw)))
    }
    #[inline]
    pub fn for_statement_init_expr_boolean_literal(
        &mut self,
        span: Span,
        value: bool,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::BooleanLiteral(self.boolean_literal(span, value)))
    }
    #[inline]
    pub fn for_statement_init_expr_null_literal(&mut self, span: Span) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::NullLiteral(self.null_literal(span)))
    }
    #[inline]
    pub fn for_statement_init_expr_reg_exp_literal(
        &mut self,
        span: Span,
        pattern: AstUtf8<B>,
        flags: AstUtf8<B>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::RegExpLiteral(
            self.reg_exp_literal(span, pattern, flags),
        ))
    }
    #[inline]
    pub fn for_statement_init_expr_template_literal(
        &mut self,
        span: Span,
        quasis: SubRange<TemplateElement<B>>,
        expressions: SubRange<Expr<B>>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::TemplateLiteral(self.template_literal(
            span,
            quasis,
            expressions,
        )))
    }
    #[inline]
    pub fn for_statement_init_expr_binary_expression(
        &mut self,
        span: Span,
        left: Expr<B>,
        right: Expr<B>,
        operator: BinaryOperator,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::BinaryExpression(
            self.binary_expression(span, left, right, operator),
        ))
    }
    #[inline]
    pub fn for_statement_init_expr_logical_expression(
        &mut self,
        span: Span,
        left: Expr<B>,
        right: Expr<B>,
        operator: LogicalOperator,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::LogicalExpression(
            self.logical_expression(span, left, right, operator),
        ))
    }
    #[inline]
    pub fn for_statement_init_expr_unary_expression(
        &mut self,
        span: Span,
        argument: Expr<B>,
        operator: UnaryOperator,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::UnaryExpression(
            self.unary_expression(span, argument, operator),
        ))
    }
    #[inline]
    pub fn for_statement_init_expr_update_expression(
        &mut self,
        span: Span,
        argument: SimpleAssignmentTarget<B>,
        operator: UpdateOperator,
        prefix: bool,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::UpdateExpression(
            self.update_expression(span, argument, operator, prefix),
        ))
    }
    #[inline]
    pub fn for_statement_init_expr_assignment_expression(
        &mut self,
        span: Span,
        left: AssignmentTarget<B>,
        right: Expr<B>,
        operator: AssignmentOperator,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::AssignmentExpression(
            self.assignment_expression(span, left, right, operator),
        ))
    }
    #[inline]
    pub fn for_statement_init_expr_conditional_expression(
        &mut self,
        span: Span,
        test: Expr<B>,
        consequent: Expr<B>,
        alternate: Expr<B>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::ConditionalExpression(
            self.conditional_expression(span, test, consequent, alternate),
        ))
    }
    #[inline]
    pub fn for_statement_init_expr_sequence_expression(
        &mut self,
        span: Span,
        expressions: SubRange<Expr<B>>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::SequenceExpression(
            self.sequence_expression(span, expressions),
        ))
    }
    #[inline]
    pub fn for_statement_init_expr_member_expression(
        &mut self,
        span: Span,
        object: Expr<B>,
        property: PropertyKey<B>,
        computed: bool,
        optional: bool,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::MemberExpression(
            self.member_expression(span, object, property, computed, optional),
        ))
    }
    #[inline]
    pub fn for_statement_init_expr_call_expression(
        &mut self,
        span: Span,
        callee: Expr<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
        arguments: SubRange<Argument<B>>,
        optional: bool,
        pure: bool,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::CallExpression(self.call_expression(
            span,
            callee,
            type_arguments,
            arguments,
            optional,
            pure,
        )))
    }
    #[inline]
    pub fn for_statement_init_expr_chain_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::ChainExpression(
            self.chain_expression(span, expression),
        ))
    }
    #[inline]
    pub fn for_statement_init_expr_new_expression(
        &mut self,
        span: Span,
        callee: Expr<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
        arguments: SubRange<Argument<B>>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::NewExpression(self.new_expression(
            span,
            callee,
            type_arguments,
            arguments,
        )))
    }
    #[inline]
    pub fn for_statement_init_expr_tagged_template_expression(
        &mut self,
        span: Span,
        tag: Expr<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
        quasi: TemplateLiteral<B>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::TaggedTemplateExpression(
            self.tagged_template_expression(span, tag, type_arguments, quasi),
        ))
    }
    #[inline]
    pub fn for_statement_init_expr_arrow_function_expression(
        &mut self,
        span: Span,
        expression: bool,
        r#async: bool,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        params: FormalParameters<B>,
        return_type: Option<TsTypeAnnotation<B>>,
        body: ArrowFunctionBody<B>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::ArrowFunctionExpression(
            self.arrow_function_expression(
                span,
                expression,
                r#async,
                type_parameters,
                params,
                return_type,
                body,
            ),
        ))
    }
    #[inline]
    pub fn for_statement_init_expr_array_expression(
        &mut self,
        span: Span,
        elements: SubRange<Option<Argument<B>>>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::ArrayExpression(self.array_expression(span, elements)))
    }
    #[inline]
    pub fn for_statement_init_expr_object_expression(
        &mut self,
        span: Span,
        properties: SubRange<ObjectPropertyKind<B>>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::ObjectExpression(
            self.object_expression(span, properties),
        ))
    }
    #[inline]
    pub fn for_statement_init_expr_parenthesized_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::ParenthesizedExpression(
            self.parenthesized_expression(span, expression),
        ))
    }
    #[inline]
    pub fn for_statement_init_expr_function(
        &mut self,
        span: Span,
        function_type: FunctionType,
        id: Option<BindingIdentifier<B>>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        this_param: Option<TsThisParameter<B>>,
        params: FormalParameters<B>,
        return_type: Option<TsTypeAnnotation<B>>,
        body: FunctionBody<B>,
        generator: bool,
        r#async: bool,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::Function(self.function(
            span,
            function_type,
            id,
            type_parameters,
            this_param,
            params,
            return_type,
            body,
            generator,
            r#async,
        )))
    }
    #[inline]
    pub fn for_statement_init_expr_class(
        &mut self,
        span: Span,
        class_type: ClassType,
        decorators: SubRange<Decorator<B>>,
        id: Option<BindingIdentifier<B>>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        super_class: Option<Expr<B>>,
        super_type_arguments: Option<TsTypeParameterInstantiation<B>>,
        implements: SubRange<TsClassImplements<B>>,
        body: ClassBody<B>,
        r#abstract: bool,
        declare: bool,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::Class(self.class(
            span,
            class_type,
            decorators,
            id,
            type_parameters,
            super_class,
            super_type_arguments,
            implements,
            body,
            r#abstract,
            declare,
        )))
    }
    #[inline]
    pub fn for_statement_init_expr_import_expression(
        &mut self,
        span: Span,
        source: Expr<B>,
        options: Option<Expr<B>>,
        phase: Option<ImportPhase>,
        sync: bool,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::ImportExpression(
            self.import_expression(span, source, options, phase, sync),
        ))
    }
    #[inline]
    pub fn for_statement_init_expr_await_expression(
        &mut self,
        span: Span,
        argument: Expr<B>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::AwaitExpression(self.await_expression(span, argument)))
    }
    #[inline]
    pub fn for_statement_init_expr_yield_expression(
        &mut self,
        span: Span,
        argument: Option<Expr<B>>,
        delegate: bool,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::YieldExpression(
            self.yield_expression(span, argument, delegate),
        ))
    }
    #[inline]
    pub fn for_statement_init_expr_private_identifier(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::PrivateIdentifier(self.private_identifier(span, name)))
    }
    #[inline]
    pub fn for_statement_init_expr_ts_as_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_annotation: TsType<B>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::TsAsExpression(self.ts_as_expression(
            span,
            expression,
            type_annotation,
        )))
    }
    #[inline]
    pub fn for_statement_init_expr_ts_satisfies_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_annotation: TsType<B>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::TsSatisfiesExpression(self.ts_satisfies_expression(
            span,
            expression,
            type_annotation,
        )))
    }
    #[inline]
    pub fn for_statement_init_expr_ts_type_assertion(
        &mut self,
        span: Span,
        type_annotation: TsType<B>,
        expression: Expr<B>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::TsTypeAssertion(self.ts_type_assertion(
            span,
            type_annotation,
            expression,
        )))
    }
    #[inline]
    pub fn for_statement_init_expr_ts_non_null_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::TsNonNullExpression(
            self.ts_non_null_expression(span, expression),
        ))
    }
    #[inline]
    pub fn for_statement_init_expr_ts_instantiation_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_arguments: TsTypeParameterInstantiation<B>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::TsInstantiationExpression(
            self.ts_instantiation_expression(span, expression, type_arguments),
        ))
    }
    #[inline]
    pub fn for_statement_init_expr_jsx_element(
        &mut self,
        span: Span,
        opening_element: JsxOpeningElement<B>,
        children: SubRange<JsxChild<B>>,
        closing_element: Option<JsxClosingElement<B>>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::JsxElement(self.jsx_element(
            span,
            opening_element,
            children,
            closing_element,
        )))
    }
    #[inline]
    pub fn for_statement_init_expr_jsx_fragment(
        &mut self,
        span: Span,
        opening_fragment: JsxOpeningFragment<B>,
        children: SubRange<JsxChild<B>>,
        closing_fragment: JsxClosingFragment<B>,
    ) -> ForStatementInit<B> {
        ForStatementInit::Expr(Expr::JsxFragment(self.jsx_fragment(
            span,
            opening_fragment,
            children,
            closing_fragment,
        )))
    }
    #[inline]
    pub fn for_statement_left_variable_declaration(
        &mut self,
        span: Span,
        kind: VariableKind,
        declarators: SubRange<VariableDeclarator<B>>,
        declare: bool,
    ) -> ForStatementLeft<B> {
        ForStatementLeft::VariableDeclaration(self.variable_declaration(
            span,
            kind,
            declarators,
            declare,
        ))
    }
    #[inline]
    pub fn for_statement_left_assignment_target_simple_assignment_target_identifier_reference(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> ForStatementLeft<B> {
        ForStatementLeft::AssignmentTarget(AssignmentTarget::SimpleAssignmentTarget(
            SimpleAssignmentTarget::IdentifierReference(self.identifier_reference(span, name)),
        ))
    }
    #[inline]
    pub fn for_statement_left_assignment_target_simple_assignment_target_member_expression(
        &mut self,
        span: Span,
        object: Expr<B>,
        property: PropertyKey<B>,
        computed: bool,
        optional: bool,
    ) -> ForStatementLeft<B> {
        ForStatementLeft::AssignmentTarget(AssignmentTarget::SimpleAssignmentTarget(
            SimpleAssignmentTarget::MemberExpression(
                self.member_expression(span, object, property, computed, optional),
            ),
        ))
    }
    #[inline]
    pub fn for_statement_left_assignment_target_simple_assignment_target_ts_as_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_annotation: TsType<B>,
    ) -> ForStatementLeft<B> {
        ForStatementLeft::AssignmentTarget(AssignmentTarget::SimpleAssignmentTarget(
            SimpleAssignmentTarget::TsAsExpression(self.ts_as_expression(
                span,
                expression,
                type_annotation,
            )),
        ))
    }
    #[inline]
    pub fn for_statement_left_assignment_target_simple_assignment_target_ts_satisfies_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_annotation: TsType<B>,
    ) -> ForStatementLeft<B> {
        ForStatementLeft::AssignmentTarget(AssignmentTarget::SimpleAssignmentTarget(
            SimpleAssignmentTarget::TsSatisfiesExpression(self.ts_satisfies_expression(
                span,
                expression,
                type_annotation,
            )),
        ))
    }
    #[inline]
    pub fn for_statement_left_assignment_target_simple_assignment_target_ts_type_assertion(
        &mut self,
        span: Span,
        type_annotation: TsType<B>,
        expression: Expr<B>,
    ) -> ForStatementLeft<B> {
        ForStatementLeft::AssignmentTarget(AssignmentTarget::SimpleAssignmentTarget(
            SimpleAssignmentTarget::TsTypeAssertion(self.ts_type_assertion(
                span,
                type_annotation,
                expression,
            )),
        ))
    }
    #[inline]
    pub fn for_statement_left_assignment_target_simple_assignment_target_ts_non_null_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
    ) -> ForStatementLeft<B> {
        ForStatementLeft::AssignmentTarget(AssignmentTarget::SimpleAssignmentTarget(
            SimpleAssignmentTarget::TsNonNullExpression(
                self.ts_non_null_expression(span, expression),
            ),
        ))
    }
    #[inline]
    pub fn for_statement_left_assignment_target_array_pattern(
        &mut self,
        span: Span,
        elements: SubRange<Option<BindingPattern<B>>>,
        rest: Option<BindingRestElement<B>>,
    ) -> ForStatementLeft<B> {
        ForStatementLeft::AssignmentTarget(AssignmentTarget::ArrayAssignmentTarget(
            self.array_pattern(span, elements, rest),
        ))
    }
    #[inline]
    pub fn for_statement_left_assignment_target_object_pattern(
        &mut self,
        span: Span,
        properties: SubRange<BindingProperty<B>>,
        rest: Option<BindingRestElement<B>>,
    ) -> ForStatementLeft<B> {
        ForStatementLeft::AssignmentTarget(AssignmentTarget::ObjectAssignmentTarget(
            self.object_pattern(span, properties, rest),
        ))
    }
    #[inline]
    pub fn arrow_function_body_function_body(
        &mut self,
        span: Span,
        directives: SubRange<Directive<B>>,
        body: SubRange<Stmt<B>>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::FunctionBody(self.function_body(span, directives, body))
    }
    #[inline]
    pub fn arrow_function_body_expr_identifier_reference(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::IdentifierReference(
            self.identifier_reference(span, name),
        ))
    }
    #[inline]
    pub fn arrow_function_body_expr_this_expression(&mut self, span: Span) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::ThisExpression(self.this_expression(span)))
    }
    #[inline]
    pub fn arrow_function_body_expr_super(&mut self, span: Span) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::Super(self.super_(span)))
    }
    #[inline]
    pub fn arrow_function_body_expr_meta_property(
        &mut self,
        span: Span,
        meta: IdentifierName<B>,
        property: IdentifierName<B>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::MetaProperty(self.meta_property(span, meta, property)))
    }
    #[inline]
    pub fn arrow_function_body_expr_string_literal(
        &mut self,
        span: Span,
        value: AstWtf8<B>,
        raw: AstUtf8<B>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::StringLiteral(self.string_literal(span, value, raw)))
    }
    #[inline]
    pub fn arrow_function_body_expr_numeric_literal(
        &mut self,
        span: Span,
        value: f64,
        raw: Option<AstUtf8<B>>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::NumericLiteral(self.numeric_literal(span, value, raw)))
    }
    #[inline]
    pub fn arrow_function_body_expr_big_int_literal(
        &mut self,
        span: Span,
        raw: AstUtf8<B>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::BigIntLiteral(self.big_int_literal(span, raw)))
    }
    #[inline]
    pub fn arrow_function_body_expr_boolean_literal(
        &mut self,
        span: Span,
        value: bool,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::BooleanLiteral(self.boolean_literal(span, value)))
    }
    #[inline]
    pub fn arrow_function_body_expr_null_literal(&mut self, span: Span) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::NullLiteral(self.null_literal(span)))
    }
    #[inline]
    pub fn arrow_function_body_expr_reg_exp_literal(
        &mut self,
        span: Span,
        pattern: AstUtf8<B>,
        flags: AstUtf8<B>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::RegExpLiteral(
            self.reg_exp_literal(span, pattern, flags),
        ))
    }
    #[inline]
    pub fn arrow_function_body_expr_template_literal(
        &mut self,
        span: Span,
        quasis: SubRange<TemplateElement<B>>,
        expressions: SubRange<Expr<B>>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::TemplateLiteral(self.template_literal(
            span,
            quasis,
            expressions,
        )))
    }
    #[inline]
    pub fn arrow_function_body_expr_binary_expression(
        &mut self,
        span: Span,
        left: Expr<B>,
        right: Expr<B>,
        operator: BinaryOperator,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::BinaryExpression(
            self.binary_expression(span, left, right, operator),
        ))
    }
    #[inline]
    pub fn arrow_function_body_expr_logical_expression(
        &mut self,
        span: Span,
        left: Expr<B>,
        right: Expr<B>,
        operator: LogicalOperator,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::LogicalExpression(
            self.logical_expression(span, left, right, operator),
        ))
    }
    #[inline]
    pub fn arrow_function_body_expr_unary_expression(
        &mut self,
        span: Span,
        argument: Expr<B>,
        operator: UnaryOperator,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::UnaryExpression(
            self.unary_expression(span, argument, operator),
        ))
    }
    #[inline]
    pub fn arrow_function_body_expr_update_expression(
        &mut self,
        span: Span,
        argument: SimpleAssignmentTarget<B>,
        operator: UpdateOperator,
        prefix: bool,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::UpdateExpression(
            self.update_expression(span, argument, operator, prefix),
        ))
    }
    #[inline]
    pub fn arrow_function_body_expr_assignment_expression(
        &mut self,
        span: Span,
        left: AssignmentTarget<B>,
        right: Expr<B>,
        operator: AssignmentOperator,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::AssignmentExpression(
            self.assignment_expression(span, left, right, operator),
        ))
    }
    #[inline]
    pub fn arrow_function_body_expr_conditional_expression(
        &mut self,
        span: Span,
        test: Expr<B>,
        consequent: Expr<B>,
        alternate: Expr<B>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::ConditionalExpression(
            self.conditional_expression(span, test, consequent, alternate),
        ))
    }
    #[inline]
    pub fn arrow_function_body_expr_sequence_expression(
        &mut self,
        span: Span,
        expressions: SubRange<Expr<B>>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::SequenceExpression(
            self.sequence_expression(span, expressions),
        ))
    }
    #[inline]
    pub fn arrow_function_body_expr_member_expression(
        &mut self,
        span: Span,
        object: Expr<B>,
        property: PropertyKey<B>,
        computed: bool,
        optional: bool,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::MemberExpression(
            self.member_expression(span, object, property, computed, optional),
        ))
    }
    #[inline]
    pub fn arrow_function_body_expr_call_expression(
        &mut self,
        span: Span,
        callee: Expr<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
        arguments: SubRange<Argument<B>>,
        optional: bool,
        pure: bool,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::CallExpression(self.call_expression(
            span,
            callee,
            type_arguments,
            arguments,
            optional,
            pure,
        )))
    }
    #[inline]
    pub fn arrow_function_body_expr_chain_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::ChainExpression(
            self.chain_expression(span, expression),
        ))
    }
    #[inline]
    pub fn arrow_function_body_expr_new_expression(
        &mut self,
        span: Span,
        callee: Expr<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
        arguments: SubRange<Argument<B>>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::NewExpression(self.new_expression(
            span,
            callee,
            type_arguments,
            arguments,
        )))
    }
    #[inline]
    pub fn arrow_function_body_expr_tagged_template_expression(
        &mut self,
        span: Span,
        tag: Expr<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
        quasi: TemplateLiteral<B>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::TaggedTemplateExpression(
            self.tagged_template_expression(span, tag, type_arguments, quasi),
        ))
    }
    #[inline]
    pub fn arrow_function_body_expr_arrow_function_expression(
        &mut self,
        span: Span,
        expression: bool,
        r#async: bool,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        params: FormalParameters<B>,
        return_type: Option<TsTypeAnnotation<B>>,
        body: ArrowFunctionBody<B>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::ArrowFunctionExpression(
            self.arrow_function_expression(
                span,
                expression,
                r#async,
                type_parameters,
                params,
                return_type,
                body,
            ),
        ))
    }
    #[inline]
    pub fn arrow_function_body_expr_array_expression(
        &mut self,
        span: Span,
        elements: SubRange<Option<Argument<B>>>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::ArrayExpression(self.array_expression(span, elements)))
    }
    #[inline]
    pub fn arrow_function_body_expr_object_expression(
        &mut self,
        span: Span,
        properties: SubRange<ObjectPropertyKind<B>>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::ObjectExpression(
            self.object_expression(span, properties),
        ))
    }
    #[inline]
    pub fn arrow_function_body_expr_parenthesized_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::ParenthesizedExpression(
            self.parenthesized_expression(span, expression),
        ))
    }
    #[inline]
    pub fn arrow_function_body_expr_function(
        &mut self,
        span: Span,
        function_type: FunctionType,
        id: Option<BindingIdentifier<B>>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        this_param: Option<TsThisParameter<B>>,
        params: FormalParameters<B>,
        return_type: Option<TsTypeAnnotation<B>>,
        body: FunctionBody<B>,
        generator: bool,
        r#async: bool,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::Function(self.function(
            span,
            function_type,
            id,
            type_parameters,
            this_param,
            params,
            return_type,
            body,
            generator,
            r#async,
        )))
    }
    #[inline]
    pub fn arrow_function_body_expr_class(
        &mut self,
        span: Span,
        class_type: ClassType,
        decorators: SubRange<Decorator<B>>,
        id: Option<BindingIdentifier<B>>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        super_class: Option<Expr<B>>,
        super_type_arguments: Option<TsTypeParameterInstantiation<B>>,
        implements: SubRange<TsClassImplements<B>>,
        body: ClassBody<B>,
        r#abstract: bool,
        declare: bool,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::Class(self.class(
            span,
            class_type,
            decorators,
            id,
            type_parameters,
            super_class,
            super_type_arguments,
            implements,
            body,
            r#abstract,
            declare,
        )))
    }
    #[inline]
    pub fn arrow_function_body_expr_import_expression(
        &mut self,
        span: Span,
        source: Expr<B>,
        options: Option<Expr<B>>,
        phase: Option<ImportPhase>,
        sync: bool,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::ImportExpression(
            self.import_expression(span, source, options, phase, sync),
        ))
    }
    #[inline]
    pub fn arrow_function_body_expr_await_expression(
        &mut self,
        span: Span,
        argument: Expr<B>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::AwaitExpression(self.await_expression(span, argument)))
    }
    #[inline]
    pub fn arrow_function_body_expr_yield_expression(
        &mut self,
        span: Span,
        argument: Option<Expr<B>>,
        delegate: bool,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::YieldExpression(
            self.yield_expression(span, argument, delegate),
        ))
    }
    #[inline]
    pub fn arrow_function_body_expr_private_identifier(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::PrivateIdentifier(self.private_identifier(span, name)))
    }
    #[inline]
    pub fn arrow_function_body_expr_ts_as_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_annotation: TsType<B>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::TsAsExpression(self.ts_as_expression(
            span,
            expression,
            type_annotation,
        )))
    }
    #[inline]
    pub fn arrow_function_body_expr_ts_satisfies_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_annotation: TsType<B>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::TsSatisfiesExpression(self.ts_satisfies_expression(
            span,
            expression,
            type_annotation,
        )))
    }
    #[inline]
    pub fn arrow_function_body_expr_ts_type_assertion(
        &mut self,
        span: Span,
        type_annotation: TsType<B>,
        expression: Expr<B>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::TsTypeAssertion(self.ts_type_assertion(
            span,
            type_annotation,
            expression,
        )))
    }
    #[inline]
    pub fn arrow_function_body_expr_ts_non_null_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::TsNonNullExpression(
            self.ts_non_null_expression(span, expression),
        ))
    }
    #[inline]
    pub fn arrow_function_body_expr_ts_instantiation_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_arguments: TsTypeParameterInstantiation<B>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::TsInstantiationExpression(
            self.ts_instantiation_expression(span, expression, type_arguments),
        ))
    }
    #[inline]
    pub fn arrow_function_body_expr_jsx_element(
        &mut self,
        span: Span,
        opening_element: JsxOpeningElement<B>,
        children: SubRange<JsxChild<B>>,
        closing_element: Option<JsxClosingElement<B>>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::JsxElement(self.jsx_element(
            span,
            opening_element,
            children,
            closing_element,
        )))
    }
    #[inline]
    pub fn arrow_function_body_expr_jsx_fragment(
        &mut self,
        span: Span,
        opening_fragment: JsxOpeningFragment<B>,
        children: SubRange<JsxChild<B>>,
        closing_fragment: JsxClosingFragment<B>,
    ) -> ArrowFunctionBody<B> {
        ArrowFunctionBody::Expr(Expr::JsxFragment(self.jsx_fragment(
            span,
            opening_fragment,
            children,
            closing_fragment,
        )))
    }
    #[inline]
    pub fn formal_parameter_item_formal_parameter(
        &mut self,
        span: Span,
        decorators: SubRange<Decorator<B>>,
        pattern: FormalParameterPattern<B>,
        type_annotation: Option<TsTypeAnnotation<B>>,
        initializer: Option<Expr<B>>,
        optional: bool,
    ) -> FormalParameterItem<B> {
        FormalParameterItem::FormalParameter(self.formal_parameter(
            span,
            decorators,
            pattern,
            type_annotation,
            initializer,
            optional,
        ))
    }
    #[inline]
    pub fn formal_parameter_item_ts_parameter_property(
        &mut self,
        span: Span,
        decorators: SubRange<Decorator<B>>,
        parameter: FormalParameter<B>,
        r#override: bool,
        readonly: bool,
        accessibility: Accessibility,
    ) -> FormalParameterItem<B> {
        FormalParameterItem::TsParameterProperty(self.ts_parameter_property(
            span,
            decorators,
            parameter,
            r#override,
            readonly,
            accessibility,
        ))
    }
    #[inline]
    pub fn formal_parameter_pattern_binding_identifier(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> FormalParameterPattern<B> {
        FormalParameterPattern::BindingIdentifier(self.binding_identifier(span, name))
    }
    #[inline]
    pub fn formal_parameter_pattern_array_pattern(
        &mut self,
        span: Span,
        elements: SubRange<Option<BindingPattern<B>>>,
        rest: Option<BindingRestElement<B>>,
    ) -> FormalParameterPattern<B> {
        FormalParameterPattern::ArrayPattern(self.array_pattern(span, elements, rest))
    }
    #[inline]
    pub fn formal_parameter_pattern_object_pattern(
        &mut self,
        span: Span,
        properties: SubRange<BindingProperty<B>>,
        rest: Option<BindingRestElement<B>>,
    ) -> FormalParameterPattern<B> {
        FormalParameterPattern::ObjectPattern(self.object_pattern(span, properties, rest))
    }
    #[inline]
    pub fn class_element_method_definition(
        &mut self,
        span: Span,
        decorators: SubRange<Decorator<B>>,
        key: PropertyKey<B>,
        value: Function<B>,
        kind: MethodDefinitionKind,
        computed: bool,
        r#static: bool,
        r#override: bool,
        optional: bool,
        r#abstract: bool,
        accessibility: Accessibility,
    ) -> ClassElement<B> {
        ClassElement::MethodDefinition(self.method_definition(
            span,
            decorators,
            key,
            value,
            kind,
            computed,
            r#static,
            r#override,
            optional,
            r#abstract,
            accessibility,
        ))
    }
    #[inline]
    pub fn class_element_property_definition(
        &mut self,
        span: Span,
        decorators: SubRange<Decorator<B>>,
        key: PropertyKey<B>,
        type_annotation: Option<TsTypeAnnotation<B>>,
        value: Option<Expr<B>>,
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
    ) -> ClassElement<B> {
        ClassElement::PropertyDefinition(self.property_definition(
            span,
            decorators,
            key,
            type_annotation,
            value,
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
    #[inline]
    pub fn class_element_static_block(
        &mut self,
        span: Span,
        body: SubRange<Stmt<B>>,
    ) -> ClassElement<B> {
        ClassElement::StaticBlock(self.static_block(span, body))
    }
    #[inline]
    pub fn class_element_ts_method_definition(
        &mut self,
        span: Span,
        decorators: SubRange<Decorator<B>>,
        key: PropertyKey<B>,
        value: TsFunction<B>,
        kind: MethodDefinitionKind,
        computed: bool,
        r#static: bool,
        r#override: bool,
        optional: bool,
        r#abstract: bool,
        accessibility: Accessibility,
    ) -> ClassElement<B> {
        ClassElement::TsMethodDefinition(self.ts_method_definition(
            span,
            decorators,
            key,
            value,
            kind,
            computed,
            r#static,
            r#override,
            optional,
            r#abstract,
            accessibility,
        ))
    }
    #[inline]
    pub fn class_element_ts_index_signature(
        &mut self,
        span: Span,
        parameters: SubRange<TsIndexSignatureParameter<B>>,
        type_annotation: TsTypeAnnotation<B>,
        readonly: bool,
        r#static: bool,
    ) -> ClassElement<B> {
        ClassElement::TsIndexSignature(self.ts_index_signature(
            span,
            parameters,
            type_annotation,
            readonly,
            r#static,
        ))
    }
    #[inline]
    pub fn import_declaration_specifier_import_specifier(
        &mut self,
        span: Span,
        imported: ModuleExportName<B>,
        local: BindingIdentifier<B>,
        import_kind: ImportOrExportKind,
    ) -> ImportDeclarationSpecifier<B> {
        ImportDeclarationSpecifier::ImportSpecifier(self.import_specifier(
            span,
            imported,
            local,
            import_kind,
        ))
    }
    #[inline]
    pub fn import_declaration_specifier_import_default_specifier(
        &mut self,
        span: Span,
        local: BindingIdentifier<B>,
    ) -> ImportDeclarationSpecifier<B> {
        ImportDeclarationSpecifier::ImportDefaultSpecifier(
            self.import_default_specifier(span, local),
        )
    }
    #[inline]
    pub fn import_declaration_specifier_import_namespace_specifier(
        &mut self,
        span: Span,
        local: BindingIdentifier<B>,
    ) -> ImportDeclarationSpecifier<B> {
        ImportDeclarationSpecifier::ImportNamespaceSpecifier(
            self.import_namespace_specifier(span, local),
        )
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_identifier_reference(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::IdentifierReference(
            self.identifier_reference(span, name),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_this_expression(
        &mut self,
        span: Span,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::ThisExpression(self.this_expression(span)))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_super(
        &mut self,
        span: Span,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::Super(self.super_(span)))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_meta_property(
        &mut self,
        span: Span,
        meta: IdentifierName<B>,
        property: IdentifierName<B>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::MetaProperty(
            self.meta_property(span, meta, property),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_string_literal(
        &mut self,
        span: Span,
        value: AstWtf8<B>,
        raw: AstUtf8<B>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::StringLiteral(
            self.string_literal(span, value, raw),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_numeric_literal(
        &mut self,
        span: Span,
        value: f64,
        raw: Option<AstUtf8<B>>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::NumericLiteral(
            self.numeric_literal(span, value, raw),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_big_int_literal(
        &mut self,
        span: Span,
        raw: AstUtf8<B>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::BigIntLiteral(self.big_int_literal(span, raw)))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_boolean_literal(
        &mut self,
        span: Span,
        value: bool,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::BooleanLiteral(self.boolean_literal(span, value)))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_null_literal(
        &mut self,
        span: Span,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::NullLiteral(self.null_literal(span)))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_reg_exp_literal(
        &mut self,
        span: Span,
        pattern: AstUtf8<B>,
        flags: AstUtf8<B>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::RegExpLiteral(
            self.reg_exp_literal(span, pattern, flags),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_template_literal(
        &mut self,
        span: Span,
        quasis: SubRange<TemplateElement<B>>,
        expressions: SubRange<Expr<B>>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::TemplateLiteral(self.template_literal(
            span,
            quasis,
            expressions,
        )))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_binary_expression(
        &mut self,
        span: Span,
        left: Expr<B>,
        right: Expr<B>,
        operator: BinaryOperator,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::BinaryExpression(
            self.binary_expression(span, left, right, operator),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_logical_expression(
        &mut self,
        span: Span,
        left: Expr<B>,
        right: Expr<B>,
        operator: LogicalOperator,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::LogicalExpression(
            self.logical_expression(span, left, right, operator),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_unary_expression(
        &mut self,
        span: Span,
        argument: Expr<B>,
        operator: UnaryOperator,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::UnaryExpression(
            self.unary_expression(span, argument, operator),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_update_expression(
        &mut self,
        span: Span,
        argument: SimpleAssignmentTarget<B>,
        operator: UpdateOperator,
        prefix: bool,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::UpdateExpression(
            self.update_expression(span, argument, operator, prefix),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_assignment_expression(
        &mut self,
        span: Span,
        left: AssignmentTarget<B>,
        right: Expr<B>,
        operator: AssignmentOperator,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::AssignmentExpression(
            self.assignment_expression(span, left, right, operator),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_conditional_expression(
        &mut self,
        span: Span,
        test: Expr<B>,
        consequent: Expr<B>,
        alternate: Expr<B>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::ConditionalExpression(
            self.conditional_expression(span, test, consequent, alternate),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_sequence_expression(
        &mut self,
        span: Span,
        expressions: SubRange<Expr<B>>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::SequenceExpression(
            self.sequence_expression(span, expressions),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_member_expression(
        &mut self,
        span: Span,
        object: Expr<B>,
        property: PropertyKey<B>,
        computed: bool,
        optional: bool,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::MemberExpression(
            self.member_expression(span, object, property, computed, optional),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_call_expression(
        &mut self,
        span: Span,
        callee: Expr<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
        arguments: SubRange<Argument<B>>,
        optional: bool,
        pure: bool,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::CallExpression(self.call_expression(
            span,
            callee,
            type_arguments,
            arguments,
            optional,
            pure,
        )))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_chain_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::ChainExpression(
            self.chain_expression(span, expression),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_new_expression(
        &mut self,
        span: Span,
        callee: Expr<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
        arguments: SubRange<Argument<B>>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::NewExpression(self.new_expression(
            span,
            callee,
            type_arguments,
            arguments,
        )))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_tagged_template_expression(
        &mut self,
        span: Span,
        tag: Expr<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
        quasi: TemplateLiteral<B>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::TaggedTemplateExpression(
            self.tagged_template_expression(span, tag, type_arguments, quasi),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_arrow_function_expression(
        &mut self,
        span: Span,
        expression: bool,
        r#async: bool,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        params: FormalParameters<B>,
        return_type: Option<TsTypeAnnotation<B>>,
        body: ArrowFunctionBody<B>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::ArrowFunctionExpression(
            self.arrow_function_expression(
                span,
                expression,
                r#async,
                type_parameters,
                params,
                return_type,
                body,
            ),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_array_expression(
        &mut self,
        span: Span,
        elements: SubRange<Option<Argument<B>>>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::ArrayExpression(
            self.array_expression(span, elements),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_object_expression(
        &mut self,
        span: Span,
        properties: SubRange<ObjectPropertyKind<B>>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::ObjectExpression(
            self.object_expression(span, properties),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_parenthesized_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::ParenthesizedExpression(
            self.parenthesized_expression(span, expression),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_function(
        &mut self,
        span: Span,
        function_type: FunctionType,
        id: Option<BindingIdentifier<B>>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        this_param: Option<TsThisParameter<B>>,
        params: FormalParameters<B>,
        return_type: Option<TsTypeAnnotation<B>>,
        body: FunctionBody<B>,
        generator: bool,
        r#async: bool,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::Function(self.function(
            span,
            function_type,
            id,
            type_parameters,
            this_param,
            params,
            return_type,
            body,
            generator,
            r#async,
        )))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_class(
        &mut self,
        span: Span,
        class_type: ClassType,
        decorators: SubRange<Decorator<B>>,
        id: Option<BindingIdentifier<B>>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        super_class: Option<Expr<B>>,
        super_type_arguments: Option<TsTypeParameterInstantiation<B>>,
        implements: SubRange<TsClassImplements<B>>,
        body: ClassBody<B>,
        r#abstract: bool,
        declare: bool,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::Class(self.class(
            span,
            class_type,
            decorators,
            id,
            type_parameters,
            super_class,
            super_type_arguments,
            implements,
            body,
            r#abstract,
            declare,
        )))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_import_expression(
        &mut self,
        span: Span,
        source: Expr<B>,
        options: Option<Expr<B>>,
        phase: Option<ImportPhase>,
        sync: bool,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::ImportExpression(
            self.import_expression(span, source, options, phase, sync),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_await_expression(
        &mut self,
        span: Span,
        argument: Expr<B>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::AwaitExpression(
            self.await_expression(span, argument),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_yield_expression(
        &mut self,
        span: Span,
        argument: Option<Expr<B>>,
        delegate: bool,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::YieldExpression(
            self.yield_expression(span, argument, delegate),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_private_identifier(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::PrivateIdentifier(
            self.private_identifier(span, name),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_ts_as_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_annotation: TsType<B>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::TsAsExpression(self.ts_as_expression(
            span,
            expression,
            type_annotation,
        )))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_ts_satisfies_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_annotation: TsType<B>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::TsSatisfiesExpression(
            self.ts_satisfies_expression(span, expression, type_annotation),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_ts_type_assertion(
        &mut self,
        span: Span,
        type_annotation: TsType<B>,
        expression: Expr<B>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::TsTypeAssertion(self.ts_type_assertion(
            span,
            type_annotation,
            expression,
        )))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_ts_non_null_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::TsNonNullExpression(
            self.ts_non_null_expression(span, expression),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_ts_instantiation_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_arguments: TsTypeParameterInstantiation<B>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::TsInstantiationExpression(
            self.ts_instantiation_expression(span, expression, type_arguments),
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_jsx_element(
        &mut self,
        span: Span,
        opening_element: JsxOpeningElement<B>,
        children: SubRange<JsxChild<B>>,
        closing_element: Option<JsxClosingElement<B>>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::JsxElement(self.jsx_element(
            span,
            opening_element,
            children,
            closing_element,
        )))
    }
    #[inline]
    pub fn export_default_declaration_kind_expr_jsx_fragment(
        &mut self,
        span: Span,
        opening_fragment: JsxOpeningFragment<B>,
        children: SubRange<JsxChild<B>>,
        closing_fragment: JsxClosingFragment<B>,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Expr(Expr::JsxFragment(self.jsx_fragment(
            span,
            opening_fragment,
            children,
            closing_fragment,
        )))
    }
    #[inline]
    pub fn export_default_declaration_kind_function(
        &mut self,
        span: Span,
        function_type: FunctionType,
        id: Option<BindingIdentifier<B>>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        this_param: Option<TsThisParameter<B>>,
        params: FormalParameters<B>,
        return_type: Option<TsTypeAnnotation<B>>,
        body: FunctionBody<B>,
        generator: bool,
        r#async: bool,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Function(self.function(
            span,
            function_type,
            id,
            type_parameters,
            this_param,
            params,
            return_type,
            body,
            generator,
            r#async,
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_class(
        &mut self,
        span: Span,
        class_type: ClassType,
        decorators: SubRange<Decorator<B>>,
        id: Option<BindingIdentifier<B>>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        super_class: Option<Expr<B>>,
        super_type_arguments: Option<TsTypeParameterInstantiation<B>>,
        implements: SubRange<TsClassImplements<B>>,
        body: ClassBody<B>,
        r#abstract: bool,
        declare: bool,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::Class(self.class(
            span,
            class_type,
            decorators,
            id,
            type_parameters,
            super_class,
            super_type_arguments,
            implements,
            body,
            r#abstract,
            declare,
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_ts_function(
        &mut self,
        span: Span,
        id: Option<BindingIdentifier<B>>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        this_param: Option<TsThisParameter<B>>,
        params: FormalParameters<B>,
        return_type: Option<TsTypeAnnotation<B>>,
        generator: bool,
        r#async: bool,
        declare: bool,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::TsFunction(self.ts_function(
            span,
            id,
            type_parameters,
            this_param,
            params,
            return_type,
            generator,
            r#async,
            declare,
        ))
    }
    #[inline]
    pub fn export_default_declaration_kind_ts_interface_declaration(
        &mut self,
        span: Span,
        id: BindingIdentifier<B>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        extends: SubRange<TsInterfaceHeritage<B>>,
        body: TsInterfaceBody<B>,
        declare: bool,
    ) -> ExportDefaultDeclarationKind<B> {
        ExportDefaultDeclarationKind::TsInterfaceDeclaration(self.ts_interface_declaration(
            span,
            id,
            type_parameters,
            extends,
            body,
            declare,
        ))
    }
    #[inline]
    pub fn ts_type_ts_any_keyword(&mut self, span: Span) -> TsType<B> {
        TsType::TsAnyKeyword(self.ts_any_keyword(span))
    }
    #[inline]
    pub fn ts_type_ts_unknown_keyword(&mut self, span: Span) -> TsType<B> {
        TsType::TsUnknownKeyword(self.ts_unknown_keyword(span))
    }
    #[inline]
    pub fn ts_type_ts_never_keyword(&mut self, span: Span) -> TsType<B> {
        TsType::TsNeverKeyword(self.ts_never_keyword(span))
    }
    #[inline]
    pub fn ts_type_ts_void_keyword(&mut self, span: Span) -> TsType<B> {
        TsType::TsVoidKeyword(self.ts_void_keyword(span))
    }
    #[inline]
    pub fn ts_type_ts_null_keyword(&mut self, span: Span) -> TsType<B> {
        TsType::TsNullKeyword(self.ts_null_keyword(span))
    }
    #[inline]
    pub fn ts_type_ts_undefined_keyword(&mut self, span: Span) -> TsType<B> {
        TsType::TsUndefinedKeyword(self.ts_undefined_keyword(span))
    }
    #[inline]
    pub fn ts_type_ts_string_keyword(&mut self, span: Span) -> TsType<B> {
        TsType::TsStringKeyword(self.ts_string_keyword(span))
    }
    #[inline]
    pub fn ts_type_ts_number_keyword(&mut self, span: Span) -> TsType<B> {
        TsType::TsNumberKeyword(self.ts_number_keyword(span))
    }
    #[inline]
    pub fn ts_type_ts_big_int_keyword(&mut self, span: Span) -> TsType<B> {
        TsType::TsBigIntKeyword(self.ts_big_int_keyword(span))
    }
    #[inline]
    pub fn ts_type_ts_boolean_keyword(&mut self, span: Span) -> TsType<B> {
        TsType::TsBooleanKeyword(self.ts_boolean_keyword(span))
    }
    #[inline]
    pub fn ts_type_ts_symbol_keyword(&mut self, span: Span) -> TsType<B> {
        TsType::TsSymbolKeyword(self.ts_symbol_keyword(span))
    }
    #[inline]
    pub fn ts_type_ts_object_keyword(&mut self, span: Span) -> TsType<B> {
        TsType::TsObjectKeyword(self.ts_object_keyword(span))
    }
    #[inline]
    pub fn ts_type_ts_intrinsic_keyword(&mut self, span: Span) -> TsType<B> {
        TsType::TsIntrinsicKeyword(self.ts_intrinsic_keyword(span))
    }
    #[inline]
    pub fn ts_type_ts_this_type(&mut self, span: Span) -> TsType<B> {
        TsType::TsThisType(self.ts_this_type(span))
    }
    #[inline]
    pub fn ts_type_ts_type_reference(
        &mut self,
        span: Span,
        type_name: TsTypeName<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
    ) -> TsType<B> {
        TsType::TsTypeReference(self.ts_type_reference(span, type_name, type_arguments))
    }
    #[inline]
    pub fn ts_type_ts_type_query(
        &mut self,
        span: Span,
        expr_name: TsTypeQueryExprName<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
    ) -> TsType<B> {
        TsType::TsTypeQuery(self.ts_type_query(span, expr_name, type_arguments))
    }
    #[inline]
    pub fn ts_type_ts_import_type(
        &mut self,
        span: Span,
        source: StringLiteral<B>,
        options: Option<Expr<B>>,
        qualifier: Option<TsImportTypeQualifier<B>>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
    ) -> TsType<B> {
        TsType::TsImportType(self.ts_import_type(span, source, options, qualifier, type_arguments))
    }
    #[inline]
    pub fn ts_type_ts_literal_type(&mut self, span: Span, literal: TsLiteral<B>) -> TsType<B> {
        TsType::TsLiteralType(self.ts_literal_type(span, literal))
    }
    #[inline]
    pub fn ts_type_ts_template_literal_type(
        &mut self,
        span: Span,
        quasis: SubRange<TemplateElement<B>>,
        types: SubRange<TsType<B>>,
    ) -> TsType<B> {
        TsType::TsTemplateLiteralType(self.ts_template_literal_type(span, quasis, types))
    }
    #[inline]
    pub fn ts_type_ts_array_type(&mut self, span: Span, element_type: TsType<B>) -> TsType<B> {
        TsType::TsArrayType(self.ts_array_type(span, element_type))
    }
    #[inline]
    pub fn ts_type_ts_indexed_access_type(
        &mut self,
        span: Span,
        object_type: TsType<B>,
        index_type: TsType<B>,
    ) -> TsType<B> {
        TsType::TsIndexedAccessType(self.ts_indexed_access_type(span, object_type, index_type))
    }
    #[inline]
    pub fn ts_type_ts_tuple_type(
        &mut self,
        span: Span,
        element_types: SubRange<TsTupleElement<B>>,
    ) -> TsType<B> {
        TsType::TsTupleType(self.ts_tuple_type(span, element_types))
    }
    #[inline]
    pub fn ts_type_ts_optional_type(
        &mut self,
        span: Span,
        type_annotation: TsType<B>,
    ) -> TsType<B> {
        TsType::TsOptionalType(self.ts_optional_type(span, type_annotation))
    }
    #[inline]
    pub fn ts_type_ts_rest_type(
        &mut self,
        span: Span,
        type_annotation: TsTupleElement<B>,
    ) -> TsType<B> {
        TsType::TsRestType(self.ts_rest_type(span, type_annotation))
    }
    #[inline]
    pub fn ts_type_ts_js_doc_nullable_type(
        &mut self,
        span: Span,
        type_annotation: TsType<B>,
        postfix: bool,
    ) -> TsType<B> {
        TsType::TsJsDocNullableType(self.ts_js_doc_nullable_type(span, type_annotation, postfix))
    }
    #[inline]
    pub fn ts_type_ts_js_doc_non_nullable_type(
        &mut self,
        span: Span,
        type_annotation: TsType<B>,
        postfix: bool,
    ) -> TsType<B> {
        TsType::TsJsDocNonNullableType(self.ts_js_doc_non_nullable_type(
            span,
            type_annotation,
            postfix,
        ))
    }
    #[inline]
    pub fn ts_type_ts_js_doc_unknown_type(&mut self, span: Span) -> TsType<B> {
        TsType::TsJsDocUnknownType(self.ts_js_doc_unknown_type(span))
    }
    #[inline]
    pub fn ts_type_ts_union_type(&mut self, span: Span, types: SubRange<TsType<B>>) -> TsType<B> {
        TsType::TsUnionType(self.ts_union_type(span, types))
    }
    #[inline]
    pub fn ts_type_ts_intersection_type(
        &mut self,
        span: Span,
        types: SubRange<TsType<B>>,
    ) -> TsType<B> {
        TsType::TsIntersectionType(self.ts_intersection_type(span, types))
    }
    #[inline]
    pub fn ts_type_ts_conditional_type(
        &mut self,
        span: Span,
        check_type: TsType<B>,
        extends_type: TsType<B>,
        true_type: TsType<B>,
        false_type: TsType<B>,
    ) -> TsType<B> {
        TsType::TsConditionalType(self.ts_conditional_type(
            span,
            check_type,
            extends_type,
            true_type,
            false_type,
        ))
    }
    #[inline]
    pub fn ts_type_ts_infer_type(
        &mut self,
        span: Span,
        type_parameter: TsTypeParameter<B>,
    ) -> TsType<B> {
        TsType::TsInferType(self.ts_infer_type(span, type_parameter))
    }
    #[inline]
    pub fn ts_type_ts_type_operator(
        &mut self,
        span: Span,
        operator: TsTypeOperatorKind,
        type_annotation: TsType<B>,
    ) -> TsType<B> {
        TsType::TsTypeOperator(self.ts_type_operator(span, operator, type_annotation))
    }
    #[inline]
    pub fn ts_type_ts_parenthesized_type(
        &mut self,
        span: Span,
        type_annotation: TsType<B>,
    ) -> TsType<B> {
        TsType::TsParenthesizedType(self.ts_parenthesized_type(span, type_annotation))
    }
    #[inline]
    pub fn ts_type_ts_function_type(
        &mut self,
        span: Span,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        this_param: Option<TsThisParameter<B>>,
        params: FormalParameters<B>,
        return_type: TsTypeAnnotation<B>,
    ) -> TsType<B> {
        TsType::TsFunctionType(self.ts_function_type(
            span,
            type_parameters,
            this_param,
            params,
            return_type,
        ))
    }
    #[inline]
    pub fn ts_type_ts_constructor_type(
        &mut self,
        span: Span,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        params: FormalParameters<B>,
        return_type: TsTypeAnnotation<B>,
        r#abstract: bool,
    ) -> TsType<B> {
        TsType::TsConstructorType(self.ts_constructor_type(
            span,
            type_parameters,
            params,
            return_type,
            r#abstract,
        ))
    }
    #[inline]
    pub fn ts_type_ts_type_predicate(
        &mut self,
        span: Span,
        parameter_name: TsTypePredicateName<B>,
        type_annotation: Option<TsTypeAnnotation<B>>,
        asserts: bool,
    ) -> TsType<B> {
        TsType::TsTypePredicate(self.ts_type_predicate(
            span,
            parameter_name,
            type_annotation,
            asserts,
        ))
    }
    #[inline]
    pub fn ts_type_ts_type_literal(
        &mut self,
        span: Span,
        members: SubRange<TsTypeElement<B>>,
    ) -> TsType<B> {
        TsType::TsTypeLiteral(self.ts_type_literal(span, members))
    }
    #[inline]
    pub fn ts_type_ts_mapped_type(
        &mut self,
        span: Span,
        key: BindingIdentifier<B>,
        constraint: TsType<B>,
        name_type: Option<TsType<B>>,
        type_annotation: Option<TsType<B>>,
        optional: TsMappedTypeModifier,
        readonly: TsMappedTypeModifier,
    ) -> TsType<B> {
        TsType::TsMappedType(self.ts_mapped_type(
            span,
            key,
            constraint,
            name_type,
            type_annotation,
            optional,
            readonly,
        ))
    }
    #[inline]
    pub fn ts_type_name_identifier_reference(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> TsTypeName<B> {
        TsTypeName::IdentifierReference(self.identifier_reference(span, name))
    }
    #[inline]
    pub fn ts_type_name_ts_qualified_name(
        &mut self,
        span: Span,
        left: TsQualifiedNameLeft<B>,
        right: IdentifierName<B>,
    ) -> TsTypeName<B> {
        TsTypeName::TsQualifiedName(self.ts_qualified_name(span, left, right))
    }
    #[inline]
    pub fn ts_qualified_name_left_identifier_reference(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> TsQualifiedNameLeft<B> {
        TsQualifiedNameLeft::IdentifierReference(self.identifier_reference(span, name))
    }
    #[inline]
    pub fn ts_qualified_name_left_identifier_name(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> TsQualifiedNameLeft<B> {
        TsQualifiedNameLeft::IdentifierName(self.identifier_name(span, name))
    }
    #[inline]
    pub fn ts_qualified_name_left_binding_identifier(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> TsQualifiedNameLeft<B> {
        TsQualifiedNameLeft::BindingIdentifier(self.binding_identifier(span, name))
    }
    #[inline]
    pub fn ts_qualified_name_left_this_expression(&mut self, span: Span) -> TsQualifiedNameLeft<B> {
        TsQualifiedNameLeft::ThisExpression(self.this_expression(span))
    }
    #[inline]
    pub fn ts_qualified_name_left_ts_qualified_name(
        &mut self,
        span: Span,
        left: TsQualifiedNameLeft<B>,
        right: IdentifierName<B>,
    ) -> TsQualifiedNameLeft<B> {
        TsQualifiedNameLeft::TsQualifiedName(self.ts_qualified_name(span, left, right))
    }
    #[inline]
    pub fn ts_import_type_qualifier_identifier_name(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> TsImportTypeQualifier<B> {
        TsImportTypeQualifier::IdentifierName(self.identifier_name(span, name))
    }
    #[inline]
    pub fn ts_import_type_qualifier_ts_qualified_name(
        &mut self,
        span: Span,
        left: TsQualifiedNameLeft<B>,
        right: IdentifierName<B>,
    ) -> TsImportTypeQualifier<B> {
        TsImportTypeQualifier::TsQualifiedName(self.ts_qualified_name(span, left, right))
    }
    #[inline]
    pub fn ts_type_query_expr_name_ts_type_name_identifier_reference(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> TsTypeQueryExprName<B> {
        TsTypeQueryExprName::TsTypeName(TsTypeName::IdentifierReference(
            self.identifier_reference(span, name),
        ))
    }
    #[inline]
    pub fn ts_type_query_expr_name_ts_type_name_ts_qualified_name(
        &mut self,
        span: Span,
        left: TsQualifiedNameLeft<B>,
        right: IdentifierName<B>,
    ) -> TsTypeQueryExprName<B> {
        TsTypeQueryExprName::TsTypeName(TsTypeName::TsQualifiedName(
            self.ts_qualified_name(span, left, right),
        ))
    }
    #[inline]
    pub fn ts_type_query_expr_name_this_expression(
        &mut self,
        span: Span,
    ) -> TsTypeQueryExprName<B> {
        TsTypeQueryExprName::ThisExpression(self.this_expression(span))
    }
    #[inline]
    pub fn ts_type_query_expr_name_ts_import_type(
        &mut self,
        span: Span,
        source: StringLiteral<B>,
        options: Option<Expr<B>>,
        qualifier: Option<TsImportTypeQualifier<B>>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
    ) -> TsTypeQueryExprName<B> {
        TsTypeQueryExprName::TsImportType(self.ts_import_type(
            span,
            source,
            options,
            qualifier,
            type_arguments,
        ))
    }
    #[inline]
    pub fn ts_literal_string_literal(
        &mut self,
        span: Span,
        value: AstWtf8<B>,
        raw: AstUtf8<B>,
    ) -> TsLiteral<B> {
        TsLiteral::StringLiteral(self.string_literal(span, value, raw))
    }
    #[inline]
    pub fn ts_literal_numeric_literal(
        &mut self,
        span: Span,
        value: f64,
        raw: Option<AstUtf8<B>>,
    ) -> TsLiteral<B> {
        TsLiteral::NumericLiteral(self.numeric_literal(span, value, raw))
    }
    #[inline]
    pub fn ts_literal_big_int_literal(&mut self, span: Span, raw: AstUtf8<B>) -> TsLiteral<B> {
        TsLiteral::BigIntLiteral(self.big_int_literal(span, raw))
    }
    #[inline]
    pub fn ts_literal_boolean_literal(&mut self, span: Span, value: bool) -> TsLiteral<B> {
        TsLiteral::BooleanLiteral(self.boolean_literal(span, value))
    }
    #[inline]
    pub fn ts_literal_template_literal(
        &mut self,
        span: Span,
        quasis: SubRange<TemplateElement<B>>,
        expressions: SubRange<Expr<B>>,
    ) -> TsLiteral<B> {
        TsLiteral::TemplateLiteral(self.template_literal(span, quasis, expressions))
    }
    #[inline]
    pub fn ts_literal_unary_expression(
        &mut self,
        span: Span,
        argument: Expr<B>,
        operator: UnaryOperator,
    ) -> TsLiteral<B> {
        TsLiteral::UnaryExpression(self.unary_expression(span, argument, operator))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_any_keyword(&mut self, span: Span) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsAnyKeyword(self.ts_any_keyword(span)))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_unknown_keyword(&mut self, span: Span) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsUnknownKeyword(self.ts_unknown_keyword(span)))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_never_keyword(&mut self, span: Span) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsNeverKeyword(self.ts_never_keyword(span)))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_void_keyword(&mut self, span: Span) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsVoidKeyword(self.ts_void_keyword(span)))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_null_keyword(&mut self, span: Span) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsNullKeyword(self.ts_null_keyword(span)))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_undefined_keyword(
        &mut self,
        span: Span,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsUndefinedKeyword(self.ts_undefined_keyword(span)))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_string_keyword(&mut self, span: Span) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsStringKeyword(self.ts_string_keyword(span)))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_number_keyword(&mut self, span: Span) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsNumberKeyword(self.ts_number_keyword(span)))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_big_int_keyword(&mut self, span: Span) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsBigIntKeyword(self.ts_big_int_keyword(span)))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_boolean_keyword(&mut self, span: Span) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsBooleanKeyword(self.ts_boolean_keyword(span)))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_symbol_keyword(&mut self, span: Span) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsSymbolKeyword(self.ts_symbol_keyword(span)))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_object_keyword(&mut self, span: Span) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsObjectKeyword(self.ts_object_keyword(span)))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_intrinsic_keyword(
        &mut self,
        span: Span,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsIntrinsicKeyword(self.ts_intrinsic_keyword(span)))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_this_type(&mut self, span: Span) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsThisType(self.ts_this_type(span)))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_type_reference(
        &mut self,
        span: Span,
        type_name: TsTypeName<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsTypeReference(self.ts_type_reference(
            span,
            type_name,
            type_arguments,
        )))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_type_query(
        &mut self,
        span: Span,
        expr_name: TsTypeQueryExprName<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsTypeQuery(self.ts_type_query(
            span,
            expr_name,
            type_arguments,
        )))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_import_type(
        &mut self,
        span: Span,
        source: StringLiteral<B>,
        options: Option<Expr<B>>,
        qualifier: Option<TsImportTypeQualifier<B>>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsImportType(self.ts_import_type(
            span,
            source,
            options,
            qualifier,
            type_arguments,
        )))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_literal_type(
        &mut self,
        span: Span,
        literal: TsLiteral<B>,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsLiteralType(self.ts_literal_type(span, literal)))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_template_literal_type(
        &mut self,
        span: Span,
        quasis: SubRange<TemplateElement<B>>,
        types: SubRange<TsType<B>>,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsTemplateLiteralType(
            self.ts_template_literal_type(span, quasis, types),
        ))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_array_type(
        &mut self,
        span: Span,
        element_type: TsType<B>,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsArrayType(self.ts_array_type(span, element_type)))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_indexed_access_type(
        &mut self,
        span: Span,
        object_type: TsType<B>,
        index_type: TsType<B>,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsIndexedAccessType(self.ts_indexed_access_type(
            span,
            object_type,
            index_type,
        )))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_tuple_type(
        &mut self,
        span: Span,
        element_types: SubRange<TsTupleElement<B>>,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsTupleType(self.ts_tuple_type(span, element_types)))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_optional_type(
        &mut self,
        span: Span,
        type_annotation: TsType<B>,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsOptionalType(
            self.ts_optional_type(span, type_annotation),
        ))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_rest_type(
        &mut self,
        span: Span,
        type_annotation: TsTupleElement<B>,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsRestType(self.ts_rest_type(span, type_annotation)))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_js_doc_nullable_type(
        &mut self,
        span: Span,
        type_annotation: TsType<B>,
        postfix: bool,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsJsDocNullableType(self.ts_js_doc_nullable_type(
            span,
            type_annotation,
            postfix,
        )))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_js_doc_non_nullable_type(
        &mut self,
        span: Span,
        type_annotation: TsType<B>,
        postfix: bool,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsJsDocNonNullableType(
            self.ts_js_doc_non_nullable_type(span, type_annotation, postfix),
        ))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_js_doc_unknown_type(
        &mut self,
        span: Span,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsJsDocUnknownType(
            self.ts_js_doc_unknown_type(span),
        ))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_union_type(
        &mut self,
        span: Span,
        types: SubRange<TsType<B>>,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsUnionType(self.ts_union_type(span, types)))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_intersection_type(
        &mut self,
        span: Span,
        types: SubRange<TsType<B>>,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsIntersectionType(
            self.ts_intersection_type(span, types),
        ))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_conditional_type(
        &mut self,
        span: Span,
        check_type: TsType<B>,
        extends_type: TsType<B>,
        true_type: TsType<B>,
        false_type: TsType<B>,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsConditionalType(self.ts_conditional_type(
            span,
            check_type,
            extends_type,
            true_type,
            false_type,
        )))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_infer_type(
        &mut self,
        span: Span,
        type_parameter: TsTypeParameter<B>,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsInferType(
            self.ts_infer_type(span, type_parameter),
        ))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_type_operator(
        &mut self,
        span: Span,
        operator: TsTypeOperatorKind,
        type_annotation: TsType<B>,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsTypeOperator(self.ts_type_operator(
            span,
            operator,
            type_annotation,
        )))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_parenthesized_type(
        &mut self,
        span: Span,
        type_annotation: TsType<B>,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsParenthesizedType(
            self.ts_parenthesized_type(span, type_annotation),
        ))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_function_type(
        &mut self,
        span: Span,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        this_param: Option<TsThisParameter<B>>,
        params: FormalParameters<B>,
        return_type: TsTypeAnnotation<B>,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsFunctionType(self.ts_function_type(
            span,
            type_parameters,
            this_param,
            params,
            return_type,
        )))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_constructor_type(
        &mut self,
        span: Span,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        params: FormalParameters<B>,
        return_type: TsTypeAnnotation<B>,
        r#abstract: bool,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsConstructorType(self.ts_constructor_type(
            span,
            type_parameters,
            params,
            return_type,
            r#abstract,
        )))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_type_predicate(
        &mut self,
        span: Span,
        parameter_name: TsTypePredicateName<B>,
        type_annotation: Option<TsTypeAnnotation<B>>,
        asserts: bool,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsTypePredicate(self.ts_type_predicate(
            span,
            parameter_name,
            type_annotation,
            asserts,
        )))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_type_literal(
        &mut self,
        span: Span,
        members: SubRange<TsTypeElement<B>>,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsTypeLiteral(self.ts_type_literal(span, members)))
    }
    #[inline]
    pub fn ts_tuple_element_ts_type_ts_mapped_type(
        &mut self,
        span: Span,
        key: BindingIdentifier<B>,
        constraint: TsType<B>,
        name_type: Option<TsType<B>>,
        type_annotation: Option<TsType<B>>,
        optional: TsMappedTypeModifier,
        readonly: TsMappedTypeModifier,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsType(TsType::TsMappedType(self.ts_mapped_type(
            span,
            key,
            constraint,
            name_type,
            type_annotation,
            optional,
            readonly,
        )))
    }
    #[inline]
    pub fn ts_tuple_element_ts_named_tuple_member(
        &mut self,
        span: Span,
        label: IdentifierName<B>,
        element_type: TsType<B>,
        optional: bool,
    ) -> TsTupleElement<B> {
        TsTupleElement::TsNamedTupleMember(self.ts_named_tuple_member(
            span,
            label,
            element_type,
            optional,
        ))
    }
    #[inline]
    pub fn ts_type_element_ts_property_signature(
        &mut self,
        span: Span,
        key: PropertyKey<B>,
        type_annotation: Option<TsTypeAnnotation<B>>,
        computed: bool,
        optional: bool,
        readonly: bool,
    ) -> TsTypeElement<B> {
        TsTypeElement::TsPropertySignature(self.ts_property_signature(
            span,
            key,
            type_annotation,
            computed,
            optional,
            readonly,
        ))
    }
    #[inline]
    pub fn ts_type_element_ts_method_signature(
        &mut self,
        span: Span,
        key: PropertyKey<B>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        this_param: Option<TsThisParameter<B>>,
        params: FormalParameters<B>,
        return_type: Option<TsTypeAnnotation<B>>,
        kind: TsMethodSignatureKind,
        computed: bool,
        optional: bool,
    ) -> TsTypeElement<B> {
        TsTypeElement::TsMethodSignature(self.ts_method_signature(
            span,
            key,
            type_parameters,
            this_param,
            params,
            return_type,
            kind,
            computed,
            optional,
        ))
    }
    #[inline]
    pub fn ts_type_element_ts_call_signature_declaration(
        &mut self,
        span: Span,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        this_param: Option<TsThisParameter<B>>,
        params: FormalParameters<B>,
        return_type: Option<TsTypeAnnotation<B>>,
    ) -> TsTypeElement<B> {
        TsTypeElement::TsCallSignatureDeclaration(self.ts_call_signature_declaration(
            span,
            type_parameters,
            this_param,
            params,
            return_type,
        ))
    }
    #[inline]
    pub fn ts_type_element_ts_construct_signature_declaration(
        &mut self,
        span: Span,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        params: FormalParameters<B>,
        return_type: Option<TsTypeAnnotation<B>>,
    ) -> TsTypeElement<B> {
        TsTypeElement::TsConstructSignatureDeclaration(self.ts_construct_signature_declaration(
            span,
            type_parameters,
            params,
            return_type,
        ))
    }
    #[inline]
    pub fn ts_type_element_ts_index_signature(
        &mut self,
        span: Span,
        parameters: SubRange<TsIndexSignatureParameter<B>>,
        type_annotation: TsTypeAnnotation<B>,
        readonly: bool,
        r#static: bool,
    ) -> TsTypeElement<B> {
        TsTypeElement::TsIndexSignature(self.ts_index_signature(
            span,
            parameters,
            type_annotation,
            readonly,
            r#static,
        ))
    }
    #[inline]
    pub fn ts_type_predicate_name_identifier_name(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> TsTypePredicateName<B> {
        TsTypePredicateName::IdentifierName(self.identifier_name(span, name))
    }
    #[inline]
    pub fn ts_type_predicate_name_ts_this_type(&mut self, span: Span) -> TsTypePredicateName<B> {
        TsTypePredicateName::TsThisType(self.ts_this_type(span))
    }
    #[inline]
    pub fn ts_enum_member_name_identifier_name(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> TsEnumMemberName<B> {
        TsEnumMemberName::IdentifierName(self.identifier_name(span, name))
    }
    #[inline]
    pub fn ts_enum_member_name_string_literal(
        &mut self,
        span: Span,
        value: AstWtf8<B>,
        raw: AstUtf8<B>,
    ) -> TsEnumMemberName<B> {
        TsEnumMemberName::StringLiteral(self.string_literal(span, value, raw))
    }
    #[inline]
    pub fn ts_enum_member_name_template_literal(
        &mut self,
        span: Span,
        quasis: SubRange<TemplateElement<B>>,
        expressions: SubRange<Expr<B>>,
    ) -> TsEnumMemberName<B> {
        TsEnumMemberName::TemplateLiteral(self.template_literal(span, quasis, expressions))
    }
    #[inline]
    pub fn ts_module_name_binding_identifier(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> TsModuleName<B> {
        TsModuleName::BindingIdentifier(self.binding_identifier(span, name))
    }
    #[inline]
    pub fn ts_module_name_string_literal(
        &mut self,
        span: Span,
        value: AstWtf8<B>,
        raw: AstUtf8<B>,
    ) -> TsModuleName<B> {
        TsModuleName::StringLiteral(self.string_literal(span, value, raw))
    }
    #[inline]
    pub fn ts_module_name_ts_qualified_name(
        &mut self,
        span: Span,
        left: TsQualifiedNameLeft<B>,
        right: IdentifierName<B>,
    ) -> TsModuleName<B> {
        TsModuleName::TsQualifiedName(self.ts_qualified_name(span, left, right))
    }
    #[inline]
    pub fn ts_module_body_ts_module_block(
        &mut self,
        span: Span,
        directives: SubRange<Directive<B>>,
        body: SubRange<Stmt<B>>,
    ) -> TsModuleBody<B> {
        TsModuleBody::TsModuleBlock(self.ts_module_block(span, directives, body))
    }
    #[inline]
    pub fn ts_module_body_ts_module_declaration(
        &mut self,
        span: Span,
        id: TsModuleName<B>,
        attributes: Option<TsTypeLiteral<B>>,
        body: Option<TsModuleBody<B>>,
        kind: TsModuleDeclarationKind,
        declare: bool,
    ) -> TsModuleBody<B> {
        TsModuleBody::TsModuleDeclaration(
            self.ts_module_declaration(span, id, attributes, body, kind, declare),
        )
    }
    #[inline]
    pub fn ts_module_reference_ts_type_name_identifier_reference(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> TsModuleReference<B> {
        TsModuleReference::TsTypeName(TsTypeName::IdentifierReference(
            self.identifier_reference(span, name),
        ))
    }
    #[inline]
    pub fn ts_module_reference_ts_type_name_ts_qualified_name(
        &mut self,
        span: Span,
        left: TsQualifiedNameLeft<B>,
        right: IdentifierName<B>,
    ) -> TsModuleReference<B> {
        TsModuleReference::TsTypeName(TsTypeName::TsQualifiedName(
            self.ts_qualified_name(span, left, right),
        ))
    }
    #[inline]
    pub fn ts_module_reference_ts_external_module_reference(
        &mut self,
        span: Span,
        expression: StringLiteral<B>,
    ) -> TsModuleReference<B> {
        TsModuleReference::TsExternalModuleReference(
            self.ts_external_module_reference(span, expression),
        )
    }
    #[inline]
    pub fn jsx_element_name_jsx_identifier(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> JsxElementName<B> {
        JsxElementName::JsxIdentifier(self.jsx_identifier(span, name))
    }
    #[inline]
    pub fn jsx_element_name_jsx_namespaced_name(
        &mut self,
        span: Span,
        namespace: JsxIdentifier<B>,
        name: JsxIdentifier<B>,
    ) -> JsxElementName<B> {
        JsxElementName::JsxNamespacedName(self.jsx_namespaced_name(span, namespace, name))
    }
    #[inline]
    pub fn jsx_element_name_jsx_member_expression(
        &mut self,
        span: Span,
        object: JsxMemberExpressionObject<B>,
        property: JsxIdentifier<B>,
    ) -> JsxElementName<B> {
        JsxElementName::JsxMemberExpression(self.jsx_member_expression(span, object, property))
    }
    #[inline]
    pub fn jsx_member_expression_object_jsx_identifier(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> JsxMemberExpressionObject<B> {
        JsxMemberExpressionObject::JsxIdentifier(self.jsx_identifier(span, name))
    }
    #[inline]
    pub fn jsx_member_expression_object_jsx_member_expression(
        &mut self,
        span: Span,
        object: JsxMemberExpressionObject<B>,
        property: JsxIdentifier<B>,
    ) -> JsxMemberExpressionObject<B> {
        JsxMemberExpressionObject::JsxMemberExpression(
            self.jsx_member_expression(span, object, property),
        )
    }
    #[inline]
    pub fn jsx_attribute_name_jsx_identifier(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> JsxAttributeName<B> {
        JsxAttributeName::JsxIdentifier(self.jsx_identifier(span, name))
    }
    #[inline]
    pub fn jsx_attribute_name_jsx_namespaced_name(
        &mut self,
        span: Span,
        namespace: JsxIdentifier<B>,
        name: JsxIdentifier<B>,
    ) -> JsxAttributeName<B> {
        JsxAttributeName::JsxNamespacedName(self.jsx_namespaced_name(span, namespace, name))
    }
    #[inline]
    pub fn jsx_attribute_item_jsx_attribute(
        &mut self,
        span: Span,
        name: JsxAttributeName<B>,
        value: Option<JsxAttributeValue<B>>,
    ) -> JsxAttributeItem<B> {
        JsxAttributeItem::JsxAttribute(self.jsx_attribute(span, name, value))
    }
    #[inline]
    pub fn jsx_attribute_item_jsx_spread_attribute(
        &mut self,
        span: Span,
        argument: Expr<B>,
    ) -> JsxAttributeItem<B> {
        JsxAttributeItem::JsxSpreadAttribute(self.jsx_spread_attribute(span, argument))
    }
    #[inline]
    pub fn jsx_attribute_value_string_literal(
        &mut self,
        span: Span,
        value: AstWtf8<B>,
        raw: AstUtf8<B>,
    ) -> JsxAttributeValue<B> {
        JsxAttributeValue::StringLiteral(self.string_literal(span, value, raw))
    }
    #[inline]
    pub fn jsx_attribute_value_jsx_expression_container(
        &mut self,
        span: Span,
        expression: JsxExpression<B>,
    ) -> JsxAttributeValue<B> {
        JsxAttributeValue::JsxExpressionContainer(self.jsx_expression_container(span, expression))
    }
    #[inline]
    pub fn jsx_attribute_value_jsx_element(
        &mut self,
        span: Span,
        opening_element: JsxOpeningElement<B>,
        children: SubRange<JsxChild<B>>,
        closing_element: Option<JsxClosingElement<B>>,
    ) -> JsxAttributeValue<B> {
        JsxAttributeValue::JsxElement(self.jsx_element(
            span,
            opening_element,
            children,
            closing_element,
        ))
    }
    #[inline]
    pub fn jsx_attribute_value_jsx_fragment(
        &mut self,
        span: Span,
        opening_fragment: JsxOpeningFragment<B>,
        children: SubRange<JsxChild<B>>,
        closing_fragment: JsxClosingFragment<B>,
    ) -> JsxAttributeValue<B> {
        JsxAttributeValue::JsxFragment(self.jsx_fragment(
            span,
            opening_fragment,
            children,
            closing_fragment,
        ))
    }
    #[inline]
    pub fn jsx_expression_expr_identifier_reference(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::IdentifierReference(
            self.identifier_reference(span, name),
        ))
    }
    #[inline]
    pub fn jsx_expression_expr_this_expression(&mut self, span: Span) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::ThisExpression(self.this_expression(span)))
    }
    #[inline]
    pub fn jsx_expression_expr_super(&mut self, span: Span) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::Super(self.super_(span)))
    }
    #[inline]
    pub fn jsx_expression_expr_meta_property(
        &mut self,
        span: Span,
        meta: IdentifierName<B>,
        property: IdentifierName<B>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::MetaProperty(self.meta_property(span, meta, property)))
    }
    #[inline]
    pub fn jsx_expression_expr_string_literal(
        &mut self,
        span: Span,
        value: AstWtf8<B>,
        raw: AstUtf8<B>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::StringLiteral(self.string_literal(span, value, raw)))
    }
    #[inline]
    pub fn jsx_expression_expr_numeric_literal(
        &mut self,
        span: Span,
        value: f64,
        raw: Option<AstUtf8<B>>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::NumericLiteral(self.numeric_literal(span, value, raw)))
    }
    #[inline]
    pub fn jsx_expression_expr_big_int_literal(
        &mut self,
        span: Span,
        raw: AstUtf8<B>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::BigIntLiteral(self.big_int_literal(span, raw)))
    }
    #[inline]
    pub fn jsx_expression_expr_boolean_literal(
        &mut self,
        span: Span,
        value: bool,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::BooleanLiteral(self.boolean_literal(span, value)))
    }
    #[inline]
    pub fn jsx_expression_expr_null_literal(&mut self, span: Span) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::NullLiteral(self.null_literal(span)))
    }
    #[inline]
    pub fn jsx_expression_expr_reg_exp_literal(
        &mut self,
        span: Span,
        pattern: AstUtf8<B>,
        flags: AstUtf8<B>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::RegExpLiteral(
            self.reg_exp_literal(span, pattern, flags),
        ))
    }
    #[inline]
    pub fn jsx_expression_expr_template_literal(
        &mut self,
        span: Span,
        quasis: SubRange<TemplateElement<B>>,
        expressions: SubRange<Expr<B>>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::TemplateLiteral(self.template_literal(
            span,
            quasis,
            expressions,
        )))
    }
    #[inline]
    pub fn jsx_expression_expr_binary_expression(
        &mut self,
        span: Span,
        left: Expr<B>,
        right: Expr<B>,
        operator: BinaryOperator,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::BinaryExpression(
            self.binary_expression(span, left, right, operator),
        ))
    }
    #[inline]
    pub fn jsx_expression_expr_logical_expression(
        &mut self,
        span: Span,
        left: Expr<B>,
        right: Expr<B>,
        operator: LogicalOperator,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::LogicalExpression(
            self.logical_expression(span, left, right, operator),
        ))
    }
    #[inline]
    pub fn jsx_expression_expr_unary_expression(
        &mut self,
        span: Span,
        argument: Expr<B>,
        operator: UnaryOperator,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::UnaryExpression(
            self.unary_expression(span, argument, operator),
        ))
    }
    #[inline]
    pub fn jsx_expression_expr_update_expression(
        &mut self,
        span: Span,
        argument: SimpleAssignmentTarget<B>,
        operator: UpdateOperator,
        prefix: bool,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::UpdateExpression(
            self.update_expression(span, argument, operator, prefix),
        ))
    }
    #[inline]
    pub fn jsx_expression_expr_assignment_expression(
        &mut self,
        span: Span,
        left: AssignmentTarget<B>,
        right: Expr<B>,
        operator: AssignmentOperator,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::AssignmentExpression(
            self.assignment_expression(span, left, right, operator),
        ))
    }
    #[inline]
    pub fn jsx_expression_expr_conditional_expression(
        &mut self,
        span: Span,
        test: Expr<B>,
        consequent: Expr<B>,
        alternate: Expr<B>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::ConditionalExpression(
            self.conditional_expression(span, test, consequent, alternate),
        ))
    }
    #[inline]
    pub fn jsx_expression_expr_sequence_expression(
        &mut self,
        span: Span,
        expressions: SubRange<Expr<B>>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::SequenceExpression(
            self.sequence_expression(span, expressions),
        ))
    }
    #[inline]
    pub fn jsx_expression_expr_member_expression(
        &mut self,
        span: Span,
        object: Expr<B>,
        property: PropertyKey<B>,
        computed: bool,
        optional: bool,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::MemberExpression(
            self.member_expression(span, object, property, computed, optional),
        ))
    }
    #[inline]
    pub fn jsx_expression_expr_call_expression(
        &mut self,
        span: Span,
        callee: Expr<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
        arguments: SubRange<Argument<B>>,
        optional: bool,
        pure: bool,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::CallExpression(self.call_expression(
            span,
            callee,
            type_arguments,
            arguments,
            optional,
            pure,
        )))
    }
    #[inline]
    pub fn jsx_expression_expr_chain_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::ChainExpression(
            self.chain_expression(span, expression),
        ))
    }
    #[inline]
    pub fn jsx_expression_expr_new_expression(
        &mut self,
        span: Span,
        callee: Expr<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
        arguments: SubRange<Argument<B>>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::NewExpression(self.new_expression(
            span,
            callee,
            type_arguments,
            arguments,
        )))
    }
    #[inline]
    pub fn jsx_expression_expr_tagged_template_expression(
        &mut self,
        span: Span,
        tag: Expr<B>,
        type_arguments: Option<TsTypeParameterInstantiation<B>>,
        quasi: TemplateLiteral<B>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::TaggedTemplateExpression(
            self.tagged_template_expression(span, tag, type_arguments, quasi),
        ))
    }
    #[inline]
    pub fn jsx_expression_expr_arrow_function_expression(
        &mut self,
        span: Span,
        expression: bool,
        r#async: bool,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        params: FormalParameters<B>,
        return_type: Option<TsTypeAnnotation<B>>,
        body: ArrowFunctionBody<B>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::ArrowFunctionExpression(
            self.arrow_function_expression(
                span,
                expression,
                r#async,
                type_parameters,
                params,
                return_type,
                body,
            ),
        ))
    }
    #[inline]
    pub fn jsx_expression_expr_array_expression(
        &mut self,
        span: Span,
        elements: SubRange<Option<Argument<B>>>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::ArrayExpression(self.array_expression(span, elements)))
    }
    #[inline]
    pub fn jsx_expression_expr_object_expression(
        &mut self,
        span: Span,
        properties: SubRange<ObjectPropertyKind<B>>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::ObjectExpression(
            self.object_expression(span, properties),
        ))
    }
    #[inline]
    pub fn jsx_expression_expr_parenthesized_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::ParenthesizedExpression(
            self.parenthesized_expression(span, expression),
        ))
    }
    #[inline]
    pub fn jsx_expression_expr_function(
        &mut self,
        span: Span,
        function_type: FunctionType,
        id: Option<BindingIdentifier<B>>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        this_param: Option<TsThisParameter<B>>,
        params: FormalParameters<B>,
        return_type: Option<TsTypeAnnotation<B>>,
        body: FunctionBody<B>,
        generator: bool,
        r#async: bool,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::Function(self.function(
            span,
            function_type,
            id,
            type_parameters,
            this_param,
            params,
            return_type,
            body,
            generator,
            r#async,
        )))
    }
    #[inline]
    pub fn jsx_expression_expr_class(
        &mut self,
        span: Span,
        class_type: ClassType,
        decorators: SubRange<Decorator<B>>,
        id: Option<BindingIdentifier<B>>,
        type_parameters: Option<TsTypeParameterDeclaration<B>>,
        super_class: Option<Expr<B>>,
        super_type_arguments: Option<TsTypeParameterInstantiation<B>>,
        implements: SubRange<TsClassImplements<B>>,
        body: ClassBody<B>,
        r#abstract: bool,
        declare: bool,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::Class(self.class(
            span,
            class_type,
            decorators,
            id,
            type_parameters,
            super_class,
            super_type_arguments,
            implements,
            body,
            r#abstract,
            declare,
        )))
    }
    #[inline]
    pub fn jsx_expression_expr_import_expression(
        &mut self,
        span: Span,
        source: Expr<B>,
        options: Option<Expr<B>>,
        phase: Option<ImportPhase>,
        sync: bool,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::ImportExpression(
            self.import_expression(span, source, options, phase, sync),
        ))
    }
    #[inline]
    pub fn jsx_expression_expr_await_expression(
        &mut self,
        span: Span,
        argument: Expr<B>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::AwaitExpression(self.await_expression(span, argument)))
    }
    #[inline]
    pub fn jsx_expression_expr_yield_expression(
        &mut self,
        span: Span,
        argument: Option<Expr<B>>,
        delegate: bool,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::YieldExpression(
            self.yield_expression(span, argument, delegate),
        ))
    }
    #[inline]
    pub fn jsx_expression_expr_private_identifier(
        &mut self,
        span: Span,
        name: AstUtf8<B>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::PrivateIdentifier(self.private_identifier(span, name)))
    }
    #[inline]
    pub fn jsx_expression_expr_ts_as_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_annotation: TsType<B>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::TsAsExpression(self.ts_as_expression(
            span,
            expression,
            type_annotation,
        )))
    }
    #[inline]
    pub fn jsx_expression_expr_ts_satisfies_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_annotation: TsType<B>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::TsSatisfiesExpression(self.ts_satisfies_expression(
            span,
            expression,
            type_annotation,
        )))
    }
    #[inline]
    pub fn jsx_expression_expr_ts_type_assertion(
        &mut self,
        span: Span,
        type_annotation: TsType<B>,
        expression: Expr<B>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::TsTypeAssertion(self.ts_type_assertion(
            span,
            type_annotation,
            expression,
        )))
    }
    #[inline]
    pub fn jsx_expression_expr_ts_non_null_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::TsNonNullExpression(
            self.ts_non_null_expression(span, expression),
        ))
    }
    #[inline]
    pub fn jsx_expression_expr_ts_instantiation_expression(
        &mut self,
        span: Span,
        expression: Expr<B>,
        type_arguments: TsTypeParameterInstantiation<B>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::TsInstantiationExpression(
            self.ts_instantiation_expression(span, expression, type_arguments),
        ))
    }
    #[inline]
    pub fn jsx_expression_expr_jsx_element(
        &mut self,
        span: Span,
        opening_element: JsxOpeningElement<B>,
        children: SubRange<JsxChild<B>>,
        closing_element: Option<JsxClosingElement<B>>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::JsxElement(self.jsx_element(
            span,
            opening_element,
            children,
            closing_element,
        )))
    }
    #[inline]
    pub fn jsx_expression_expr_jsx_fragment(
        &mut self,
        span: Span,
        opening_fragment: JsxOpeningFragment<B>,
        children: SubRange<JsxChild<B>>,
        closing_fragment: JsxClosingFragment<B>,
    ) -> JsxExpression<B> {
        JsxExpression::Expr(Expr::JsxFragment(self.jsx_fragment(
            span,
            opening_fragment,
            children,
            closing_fragment,
        )))
    }
    #[inline]
    pub fn jsx_expression_jsx_empty_expression(&mut self, span: Span) -> JsxExpression<B> {
        JsxExpression::JsxEmptyExpression(self.jsx_empty_expression(span))
    }
    #[inline]
    pub fn jsx_child_jsx_text(&mut self, span: Span, value: AstUtf8<B>) -> JsxChild<B> {
        JsxChild::JsxText(self.jsx_text(span, value))
    }
    #[inline]
    pub fn jsx_child_jsx_expression_container(
        &mut self,
        span: Span,
        expression: JsxExpression<B>,
    ) -> JsxChild<B> {
        JsxChild::JsxExpressionContainer(self.jsx_expression_container(span, expression))
    }
    #[inline]
    pub fn jsx_child_jsx_spread_child(&mut self, span: Span, expression: Expr<B>) -> JsxChild<B> {
        JsxChild::JsxSpreadChild(self.jsx_spread_child(span, expression))
    }
    #[inline]
    pub fn jsx_child_jsx_element(
        &mut self,
        span: Span,
        opening_element: JsxOpeningElement<B>,
        children: SubRange<JsxChild<B>>,
        closing_element: Option<JsxClosingElement<B>>,
    ) -> JsxChild<B> {
        JsxChild::JsxElement(self.jsx_element(span, opening_element, children, closing_element))
    }
    #[inline]
    pub fn jsx_child_jsx_fragment(
        &mut self,
        span: Span,
        opening_fragment: JsxOpeningFragment<B>,
        children: SubRange<JsxChild<B>>,
        closing_fragment: JsxClosingFragment<B>,
    ) -> JsxChild<B> {
        JsxChild::JsxFragment(self.jsx_fragment(span, opening_fragment, children, closing_fragment))
    }
}
