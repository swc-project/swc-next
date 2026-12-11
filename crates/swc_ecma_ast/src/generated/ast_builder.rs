#![allow(
    unused,
    clippy::useless_conversion,
    clippy::identity_op,
    clippy::too_many_arguments
)]
use crate::generated::ast_payload::*;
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
    pub fn identifier_reference(&mut self, span: Span, name: AstUtf8<B>) -> IdentifierReference<B> {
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
                optional_node_id: (update).map_or(u32::MAX, |node| node.node_id().index() as u32),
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
                optional_node_id: (handler).map_or(u32::MAX, |node| node.node_id().index() as u32),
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
                optional_node_id: (value).map_or(u32::MAX, |node| node.node_id().index() as u32),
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
    pub fn block_statement(&mut self, span: Span, body: SubRange<Stmt<B>>) -> BlockStatement<B> {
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
                optional_node_id: (options).map_or(u32::MAX, |node| node.node_id().index() as u32),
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
                optional_node_id: (source).map_or(u32::MAX, |node| node.node_id().index() as u32),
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
                    declaration: declaration.map_or(u32::MAX, |node| node.node_id().index() as u32),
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
        TsAnyKeyword(self.add_node(span, NodeKind::TsAnyKeyword, 0, NodePayload { raw: [0; 8] }))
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
                optional_node_id: (options).map_or(u32::MAX, |node| node.node_id().index() as u32),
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
                optional_node_id: (default).map_or(u32::MAX, |node| node.node_id().index() as u32),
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
                    initializer: initializer.map_or(u32::MAX, |node| node.node_id().index() as u32),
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
    pub fn jsx_spread_attribute(&mut self, span: Span, argument: Expr<B>) -> JsxSpreadAttribute<B> {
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
