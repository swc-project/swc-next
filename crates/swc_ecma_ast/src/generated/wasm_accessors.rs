use super::*;
wasm_enum!(
    SourceType,
    Lang,
    MethodDefinitionKind,
    Accessibility,
    ClassType,
    BinaryOperator,
    LogicalOperator,
    UnaryOperator,
    UpdateOperator,
    AssignmentOperator,
    VariableKind,
    FunctionType,
    FormalParameterKind,
    PropertyKind,
    ImportOrExportKind,
    ImportPhase,
    TsTypeOperatorKind,
    TsMethodSignatureKind,
    TsModuleDeclarationKind,
    TsMappedTypeModifier
);
impl<B> Wire for Program<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for Program<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for Program<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for Stmt<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for Stmt<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for Stmt<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for Decl<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for Decl<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for Decl<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for Expr<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for Expr<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for Expr<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for BindingPattern<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for BindingPattern<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for BindingPattern<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for AssignmentTarget<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for AssignmentTarget<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for AssignmentTarget<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for SimpleAssignmentTarget<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for SimpleAssignmentTarget<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for SimpleAssignmentTarget<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for PropertyKey<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for PropertyKey<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for PropertyKey<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ModuleExportName<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ModuleExportName<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ModuleExportName<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for Argument<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for Argument<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for Argument<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ObjectPropertyKind<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ObjectPropertyKind<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ObjectPropertyKind<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ForStatementInit<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ForStatementInit<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ForStatementInit<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ForStatementLeft<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ForStatementLeft<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ForStatementLeft<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ArrowFunctionBody<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ArrowFunctionBody<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ArrowFunctionBody<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for FormalParameterItem<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for FormalParameterItem<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for FormalParameterItem<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for FormalParameterPattern<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for FormalParameterPattern<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for FormalParameterPattern<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ClassElement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ClassElement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ClassElement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ImportDeclarationSpecifier<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ImportDeclarationSpecifier<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ImportDeclarationSpecifier<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ExportDefaultDeclarationKind<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ExportDefaultDeclarationKind<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ExportDefaultDeclarationKind<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for Super<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for Super<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for Super<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ThisExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ThisExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ThisExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for StringLiteral<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for StringLiteral<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for StringLiteral<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for NumericLiteral<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for NumericLiteral<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for NumericLiteral<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for BigIntLiteral<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for BigIntLiteral<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for BigIntLiteral<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for BooleanLiteral<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for BooleanLiteral<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for BooleanLiteral<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for NullLiteral<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for NullLiteral<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for NullLiteral<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for RegExpLiteral<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for RegExpLiteral<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for RegExpLiteral<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TemplateLiteral<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TemplateLiteral<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TemplateLiteral<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TemplateElement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TemplateElement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TemplateElement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for IdentifierReference<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for IdentifierReference<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for IdentifierReference<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for PrivateIdentifier<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for PrivateIdentifier<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for PrivateIdentifier<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for BindingIdentifier<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for BindingIdentifier<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for BindingIdentifier<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for IdentifierName<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for IdentifierName<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for IdentifierName<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for LabelIdentifier<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for LabelIdentifier<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for LabelIdentifier<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for AssignmentPattern<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for AssignmentPattern<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for AssignmentPattern<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for BindingRestElement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for BindingRestElement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for BindingRestElement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ArrayPattern<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ArrayPattern<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ArrayPattern<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ObjectPattern<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ObjectPattern<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ObjectPattern<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for BindingProperty<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for BindingProperty<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for BindingProperty<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for BinaryExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for BinaryExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for BinaryExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for LogicalExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for LogicalExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for LogicalExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ConditionalExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ConditionalExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ConditionalExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for UnaryExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for UnaryExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for UnaryExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for UpdateExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for UpdateExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for UpdateExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for AssignmentExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for AssignmentExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for AssignmentExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for VariableDeclaration<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for VariableDeclaration<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for VariableDeclaration<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for VariableDeclarator<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for VariableDeclarator<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for VariableDeclarator<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for IfStatement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for IfStatement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for IfStatement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for SwitchStatement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for SwitchStatement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for SwitchStatement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for SwitchCase<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for SwitchCase<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for SwitchCase<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ForStatement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ForStatement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ForStatement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ForInStatement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ForInStatement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ForInStatement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ForOfStatement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ForOfStatement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ForOfStatement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TryStatement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TryStatement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TryStatement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for CatchClause<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for CatchClause<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for CatchClause<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for BreakStatement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for BreakStatement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for BreakStatement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ContinueStatement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ContinueStatement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ContinueStatement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for LabeledStatement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for LabeledStatement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for LabeledStatement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ExpressionStatement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ExpressionStatement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ExpressionStatement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ReturnStatement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ReturnStatement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ReturnStatement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ThrowStatement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ThrowStatement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ThrowStatement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for DebuggerStatement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for DebuggerStatement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for DebuggerStatement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for EmptyStatement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for EmptyStatement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for EmptyStatement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for Directive<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for Directive<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for Directive<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for Decorator<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for Decorator<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for Decorator<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for Class<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for Class<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for Class<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ClassBody<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ClassBody<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ClassBody<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for MethodDefinition<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for MethodDefinition<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for MethodDefinition<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for PropertyDefinition<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for PropertyDefinition<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for PropertyDefinition<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for StaticBlock<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for StaticBlock<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for StaticBlock<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for Function<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for Function<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for Function<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for FunctionBody<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for FunctionBody<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for FunctionBody<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for BlockStatement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for BlockStatement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for BlockStatement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for WhileStatement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for WhileStatement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for WhileStatement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for DoWhileStatement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for DoWhileStatement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for DoWhileStatement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for WithStatement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for WithStatement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for WithStatement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for FormalParameters<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for FormalParameters<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for FormalParameters<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for FormalParameter<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for FormalParameter<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for FormalParameter<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for FormalParameterRest<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for FormalParameterRest<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for FormalParameterRest<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ArrayExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ArrayExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ArrayExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ObjectExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ObjectExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ObjectExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for SpreadElement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for SpreadElement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for SpreadElement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ObjectProperty<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ObjectProperty<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ObjectProperty<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ParenthesizedExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ParenthesizedExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ParenthesizedExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ArrowFunctionExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ArrowFunctionExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ArrowFunctionExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for SequenceExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for SequenceExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for SequenceExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for MemberExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for MemberExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for MemberExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for CallExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for CallExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for CallExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ChainExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ChainExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ChainExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TaggedTemplateExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TaggedTemplateExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TaggedTemplateExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for NewExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for NewExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for NewExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for AwaitExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for AwaitExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for AwaitExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for YieldExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for YieldExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for YieldExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for MetaProperty<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for MetaProperty<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for MetaProperty<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ImportExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ImportExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ImportExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ImportDeclaration<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ImportDeclaration<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ImportDeclaration<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ImportSpecifier<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ImportSpecifier<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ImportSpecifier<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ImportDefaultSpecifier<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ImportDefaultSpecifier<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ImportDefaultSpecifier<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ImportNamespaceSpecifier<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ImportNamespaceSpecifier<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ImportNamespaceSpecifier<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ImportAttribute<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ImportAttribute<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ImportAttribute<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ExportNamedDeclaration<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ExportNamedDeclaration<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ExportNamedDeclaration<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ExportDefaultDeclaration<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ExportDefaultDeclaration<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ExportDefaultDeclaration<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ExportAllDeclaration<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ExportAllDeclaration<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ExportAllDeclaration<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for ExportSpecifier<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for ExportSpecifier<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for ExportSpecifier<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for Hashbang<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for Hashbang<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for Hashbang<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsType<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsType<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsType<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsTypeName<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsTypeName<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsTypeName<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsQualifiedNameLeft<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsQualifiedNameLeft<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsQualifiedNameLeft<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsImportTypeQualifier<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsImportTypeQualifier<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsImportTypeQualifier<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsTypeQueryExprName<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsTypeQueryExprName<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsTypeQueryExprName<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsLiteral<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsLiteral<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsLiteral<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsTupleElement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsTupleElement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsTupleElement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsTypeElement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsTypeElement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsTypeElement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsTypePredicateName<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsTypePredicateName<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsTypePredicateName<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsEnumMemberName<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsEnumMemberName<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsEnumMemberName<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsModuleName<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsModuleName<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsModuleName<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsModuleBody<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsModuleBody<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsModuleBody<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsModuleReference<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsModuleReference<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsModuleReference<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsFunction<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsFunction<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsFunction<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsMethodDefinition<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsMethodDefinition<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsMethodDefinition<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsTypeAnnotation<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsTypeAnnotation<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsTypeAnnotation<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsAnyKeyword<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsAnyKeyword<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsAnyKeyword<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsUnknownKeyword<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsUnknownKeyword<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsUnknownKeyword<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsNeverKeyword<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsNeverKeyword<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsNeverKeyword<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsVoidKeyword<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsVoidKeyword<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsVoidKeyword<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsNullKeyword<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsNullKeyword<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsNullKeyword<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsUndefinedKeyword<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsUndefinedKeyword<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsUndefinedKeyword<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsStringKeyword<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsStringKeyword<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsStringKeyword<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsNumberKeyword<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsNumberKeyword<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsNumberKeyword<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsBigIntKeyword<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsBigIntKeyword<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsBigIntKeyword<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsBooleanKeyword<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsBooleanKeyword<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsBooleanKeyword<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsSymbolKeyword<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsSymbolKeyword<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsSymbolKeyword<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsObjectKeyword<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsObjectKeyword<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsObjectKeyword<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsIntrinsicKeyword<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsIntrinsicKeyword<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsIntrinsicKeyword<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsThisType<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsThisType<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsThisType<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsTypeReference<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsTypeReference<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsTypeReference<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsQualifiedName<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsQualifiedName<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsQualifiedName<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsTypeQuery<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsTypeQuery<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsTypeQuery<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsImportType<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsImportType<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsImportType<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsTypeParameter<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsTypeParameter<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsTypeParameter<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsTypeParameterDeclaration<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsTypeParameterDeclaration<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsTypeParameterDeclaration<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsTypeParameterInstantiation<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsTypeParameterInstantiation<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsTypeParameterInstantiation<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsLiteralType<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsLiteralType<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsLiteralType<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsTemplateLiteralType<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsTemplateLiteralType<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsTemplateLiteralType<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsArrayType<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsArrayType<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsArrayType<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsIndexedAccessType<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsIndexedAccessType<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsIndexedAccessType<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsTupleType<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsTupleType<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsTupleType<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsNamedTupleMember<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsNamedTupleMember<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsNamedTupleMember<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsOptionalType<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsOptionalType<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsOptionalType<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsRestType<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsRestType<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsRestType<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsJsDocNullableType<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsJsDocNullableType<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsJsDocNullableType<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsJsDocNonNullableType<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsJsDocNonNullableType<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsJsDocNonNullableType<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsJsDocUnknownType<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsJsDocUnknownType<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsJsDocUnknownType<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsUnionType<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsUnionType<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsUnionType<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsIntersectionType<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsIntersectionType<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsIntersectionType<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsConditionalType<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsConditionalType<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsConditionalType<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsInferType<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsInferType<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsInferType<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsTypeOperator<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsTypeOperator<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsTypeOperator<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsParenthesizedType<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsParenthesizedType<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsParenthesizedType<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsFunctionType<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsFunctionType<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsFunctionType<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsConstructorType<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsConstructorType<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsConstructorType<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsTypePredicate<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsTypePredicate<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsTypePredicate<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsTypeLiteral<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsTypeLiteral<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsTypeLiteral<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsMappedType<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsMappedType<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsMappedType<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsPropertySignature<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsPropertySignature<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsPropertySignature<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsMethodSignature<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsMethodSignature<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsMethodSignature<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsCallSignatureDeclaration<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsCallSignatureDeclaration<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsCallSignatureDeclaration<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsConstructSignatureDeclaration<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsConstructSignatureDeclaration<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsConstructSignatureDeclaration<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsIndexSignature<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsIndexSignature<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsIndexSignature<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsTypeAliasDeclaration<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsTypeAliasDeclaration<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsTypeAliasDeclaration<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsInterfaceDeclaration<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsInterfaceDeclaration<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsInterfaceDeclaration<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsInterfaceBody<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsInterfaceBody<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsInterfaceBody<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsInterfaceHeritage<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsInterfaceHeritage<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsInterfaceHeritage<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsClassImplements<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsClassImplements<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsClassImplements<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsEnumDeclaration<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsEnumDeclaration<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsEnumDeclaration<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsEnumBody<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsEnumBody<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsEnumBody<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsEnumMember<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsEnumMember<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsEnumMember<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsModuleDeclaration<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsModuleDeclaration<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsModuleDeclaration<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsModuleBlock<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsModuleBlock<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsModuleBlock<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsGlobalDeclaration<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsGlobalDeclaration<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsGlobalDeclaration<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsParameterProperty<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsParameterProperty<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsParameterProperty<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsThisParameter<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsThisParameter<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsThisParameter<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsAsExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsAsExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsAsExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsSatisfiesExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsSatisfiesExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsSatisfiesExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsTypeAssertion<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsTypeAssertion<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsTypeAssertion<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsNonNullExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsNonNullExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsNonNullExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsInstantiationExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsInstantiationExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsInstantiationExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsExportAssignment<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsExportAssignment<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsExportAssignment<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsNamespaceExportDeclaration<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsNamespaceExportDeclaration<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsNamespaceExportDeclaration<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsImportEqualsDeclaration<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsImportEqualsDeclaration<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsImportEqualsDeclaration<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsExternalModuleReference<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsExternalModuleReference<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsExternalModuleReference<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for TsIndexSignatureParameter<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for TsIndexSignatureParameter<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for TsIndexSignatureParameter<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for JsxElementName<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for JsxElementName<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for JsxElementName<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for JsxMemberExpressionObject<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for JsxMemberExpressionObject<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for JsxMemberExpressionObject<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for JsxAttributeName<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for JsxAttributeName<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for JsxAttributeName<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for JsxAttributeItem<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for JsxAttributeItem<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for JsxAttributeItem<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for JsxAttributeValue<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for JsxAttributeValue<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for JsxAttributeValue<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for JsxExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for JsxExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for JsxExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for JsxChild<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for JsxChild<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for JsxChild<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for JsxElement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for JsxElement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for JsxElement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for JsxOpeningElement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for JsxOpeningElement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for JsxOpeningElement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for JsxClosingElement<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for JsxClosingElement<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for JsxClosingElement<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for JsxFragment<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for JsxFragment<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for JsxFragment<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for JsxOpeningFragment<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for JsxOpeningFragment<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for JsxOpeningFragment<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for JsxClosingFragment<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for JsxClosingFragment<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for JsxClosingFragment<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for JsxIdentifier<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for JsxIdentifier<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for JsxIdentifier<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for JsxNamespacedName<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for JsxNamespacedName<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for JsxNamespacedName<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for JsxMemberExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for JsxMemberExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for JsxMemberExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for JsxAttribute<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for JsxAttribute<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for JsxAttribute<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for JsxSpreadAttribute<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for JsxSpreadAttribute<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for JsxSpreadAttribute<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for JsxExpressionContainer<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for JsxExpressionContainer<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for JsxExpressionContainer<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for JsxEmptyExpression<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for JsxEmptyExpression<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for JsxEmptyExpression<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for JsxText<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for JsxText<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for JsxText<B> {
    const DEFAULT: Option<u32> = None;
}
impl<B> Wire for JsxSpreadChild<B> {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
    }
}
impl<B> OptionalWire for JsxSpreadChild<B> {
    const NONE: u32 = u32::MAX;
}
impl<B> WireDefault for JsxSpreadChild<B> {
    const DEFAULT: Option<u32> = None;
}
impl<T> Wire for SubRange<T> {
    type Raw = u64;
    fn encode(self) -> u64 {
        super::super::wire::pack(self.start.raw(), self.end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = unpack(raw);
        SubRange::new(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
    }
}
impl<T> WireDefault for SubRange<T> {
    const DEFAULT: Option<u64> = Some(0);
}
impl<B> Wire for AstUtf8<B> {
    type Raw = u64;
    fn encode(self) -> u64 {
        self.raw()
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = unpack(raw);
        Self::new(start, end)
    }
}
impl<B> OptionalWire for AstUtf8<B> {
    const NONE: u64 = u64::MAX;
}
impl<B> WireDefault for AstUtf8<B> {
    const DEFAULT: Option<u64> = Some(0);
}
impl<B> Wire for AstWtf8<B> {
    type Raw = u64;
    fn encode(self) -> u64 {
        self.raw()
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = unpack(raw);
        Self::new(start, end)
    }
}
impl<B> WireDefault for AstWtf8<B> {
    const DEFAULT: Option<u64> = Some(0);
}
wasm_node! {
    B, Program, program => ast_build_program; directives : SubRange < Directive < B > >,
    SubRange < Directive >, directives => ast_program_get_directives, set_directives =>
    ast_program_set_directives; body : SubRange < Stmt < B > >, SubRange < Stmt >, body
    => ast_program_get_body, set_body => ast_program_set_body; hashbang : Option <
    Hashbang < B > >, Option < Hashbang >, hashbang => ast_program_get_hashbang,
    set_hashbang => ast_program_set_hashbang;
}
wasm_node! {
    B, Super, super_ => ast_build_super;
}
wasm_node! {
    B, ThisExpression, this_expression => ast_build_this_expression;
}
wasm_node! {
    B, StringLiteral, string_literal => ast_build_string_literal; value : AstWtf8 < B >,
    AstWtf8, value => ast_string_literal_get_value, set_value =>
    ast_string_literal_set_value; raw : AstUtf8 < B >, AstUtf8, raw =>
    ast_string_literal_get_raw, set_raw => ast_string_literal_set_raw;
}
wasm_node! {
    B, NumericLiteral, numeric_literal => ast_build_numeric_literal; value : f64, f64,
    value => ast_numeric_literal_get_value, set_value => ast_numeric_literal_set_value;
    raw : Option < AstUtf8 < B > >, Option < AstUtf8 >, raw =>
    ast_numeric_literal_get_raw, set_raw => ast_numeric_literal_set_raw;
}
wasm_node! {
    B, BigIntLiteral, big_int_literal => ast_build_big_int_literal; raw : AstUtf8 < B >,
    AstUtf8, raw => ast_big_int_literal_get_raw, set_raw => ast_big_int_literal_set_raw;
}
wasm_node! {
    B, BooleanLiteral, boolean_literal => ast_build_boolean_literal; value : bool, bool,
    value => ast_boolean_literal_get_value, set_value => ast_boolean_literal_set_value;
}
wasm_node! {
    B, NullLiteral, null_literal => ast_build_null_literal;
}
wasm_node! {
    B, RegExpLiteral, reg_exp_literal => ast_build_reg_exp_literal; pattern : AstUtf8 < B
    >, AstUtf8, pattern => ast_reg_exp_literal_get_pattern, set_pattern =>
    ast_reg_exp_literal_set_pattern; flags : AstUtf8 < B >, AstUtf8, flags =>
    ast_reg_exp_literal_get_flags, set_flags => ast_reg_exp_literal_set_flags;
}
wasm_node! {
    B, TemplateLiteral, template_literal => ast_build_template_literal; quasis : SubRange
    < TemplateElement < B > >, SubRange < TemplateElement >, quasis =>
    ast_template_literal_get_quasis, set_quasis => ast_template_literal_set_quasis;
    expressions : SubRange < Expr < B > >, SubRange < Expr >, expressions =>
    ast_template_literal_get_expressions, set_expressions =>
    ast_template_literal_set_expressions;
}
wasm_node! {
    B, TemplateElement, template_element => ast_build_template_element; cooked : AstWtf8
    < B >, AstWtf8, cooked => ast_template_element_get_cooked, set_cooked =>
    ast_template_element_set_cooked; raw : AstUtf8 < B >, AstUtf8, raw =>
    ast_template_element_get_raw, set_raw => ast_template_element_set_raw; tail : bool,
    bool, tail => ast_template_element_get_tail, set_tail =>
    ast_template_element_set_tail; is_cooked_undefined : bool, bool, is_cooked_undefined
    => ast_template_element_get_is_cooked_undefined, set_is_cooked_undefined =>
    ast_template_element_set_is_cooked_undefined;
}
wasm_node! {
    B, IdentifierReference, identifier_reference => ast_build_identifier_reference; name
    : AstUtf8 < B >, AstUtf8, name => ast_identifier_reference_get_name, set_name =>
    ast_identifier_reference_set_name;
}
wasm_node! {
    B, PrivateIdentifier, private_identifier => ast_build_private_identifier; name :
    AstUtf8 < B >, AstUtf8, name => ast_private_identifier_get_name, set_name =>
    ast_private_identifier_set_name;
}
wasm_node! {
    B, BindingIdentifier, binding_identifier => ast_build_binding_identifier; name :
    AstUtf8 < B >, AstUtf8, name => ast_binding_identifier_get_name, set_name =>
    ast_binding_identifier_set_name;
}
wasm_node! {
    B, IdentifierName, identifier_name => ast_build_identifier_name; name : AstUtf8 < B
    >, AstUtf8, name => ast_identifier_name_get_name, set_name =>
    ast_identifier_name_set_name;
}
wasm_node! {
    B, LabelIdentifier, label_identifier => ast_build_label_identifier; name : AstUtf8 <
    B >, AstUtf8, name => ast_label_identifier_get_name, set_name =>
    ast_label_identifier_set_name;
}
wasm_node! {
    B, AssignmentPattern, assignment_pattern => ast_build_assignment_pattern; left :
    BindingPattern < B >, BindingPattern, left => ast_assignment_pattern_get_left,
    set_left => ast_assignment_pattern_set_left; right : Expr < B >, Expr, right =>
    ast_assignment_pattern_get_right, set_right => ast_assignment_pattern_set_right;
}
wasm_node! {
    B, BindingRestElement, binding_rest_element => ast_build_binding_rest_element;
    argument : BindingPattern < B >, BindingPattern, argument =>
    ast_binding_rest_element_get_argument, set_argument =>
    ast_binding_rest_element_set_argument;
}
wasm_node! {
    B, ArrayPattern, array_pattern => ast_build_array_pattern; elements : SubRange <
    Option < BindingPattern < B > > >, SubRange < Option < BindingPattern > >, elements
    => ast_array_pattern_get_elements, set_elements => ast_array_pattern_set_elements;
    rest : Option < BindingRestElement < B > >, Option < BindingRestElement >, rest =>
    ast_array_pattern_get_rest, set_rest => ast_array_pattern_set_rest;
}
wasm_node! {
    B, ObjectPattern, object_pattern => ast_build_object_pattern; properties : SubRange <
    BindingProperty < B > >, SubRange < BindingProperty >, properties =>
    ast_object_pattern_get_properties, set_properties =>
    ast_object_pattern_set_properties; rest : Option < BindingRestElement < B > >, Option
    < BindingRestElement >, rest => ast_object_pattern_get_rest, set_rest =>
    ast_object_pattern_set_rest;
}
wasm_node! {
    B, BindingProperty, binding_property => ast_build_binding_property; key : PropertyKey
    < B >, PropertyKey, key => ast_binding_property_get_key, set_key =>
    ast_binding_property_set_key; value : BindingPattern < B >, BindingPattern, value =>
    ast_binding_property_get_value, set_value => ast_binding_property_set_value;
    shorthand : bool, bool, shorthand => ast_binding_property_get_shorthand,
    set_shorthand => ast_binding_property_set_shorthand; computed : bool, bool, computed
    => ast_binding_property_get_computed, set_computed =>
    ast_binding_property_set_computed;
}
wasm_node! {
    B, BinaryExpression, binary_expression => ast_build_binary_expression; left : Expr <
    B >, Expr, left => ast_binary_expression_get_left, set_left =>
    ast_binary_expression_set_left; right : Expr < B >, Expr, right =>
    ast_binary_expression_get_right, set_right => ast_binary_expression_set_right;
    operator : BinaryOperator, BinaryOperator, operator =>
    ast_binary_expression_get_operator, set_operator =>
    ast_binary_expression_set_operator;
}
wasm_node! {
    B, LogicalExpression, logical_expression => ast_build_logical_expression; left : Expr
    < B >, Expr, left => ast_logical_expression_get_left, set_left =>
    ast_logical_expression_set_left; right : Expr < B >, Expr, right =>
    ast_logical_expression_get_right, set_right => ast_logical_expression_set_right;
    operator : LogicalOperator, LogicalOperator, operator =>
    ast_logical_expression_get_operator, set_operator =>
    ast_logical_expression_set_operator;
}
wasm_node! {
    B, ConditionalExpression, conditional_expression => ast_build_conditional_expression;
    test : Expr < B >, Expr, test => ast_conditional_expression_get_test, set_test =>
    ast_conditional_expression_set_test; consequent : Expr < B >, Expr, consequent =>
    ast_conditional_expression_get_consequent, set_consequent =>
    ast_conditional_expression_set_consequent; alternate : Expr < B >, Expr, alternate =>
    ast_conditional_expression_get_alternate, set_alternate =>
    ast_conditional_expression_set_alternate;
}
wasm_node! {
    B, UnaryExpression, unary_expression => ast_build_unary_expression; argument : Expr <
    B >, Expr, argument => ast_unary_expression_get_argument, set_argument =>
    ast_unary_expression_set_argument; operator : UnaryOperator, UnaryOperator, operator
    => ast_unary_expression_get_operator, set_operator =>
    ast_unary_expression_set_operator;
}
wasm_node! {
    B, UpdateExpression, update_expression => ast_build_update_expression; argument :
    SimpleAssignmentTarget < B >, SimpleAssignmentTarget, argument =>
    ast_update_expression_get_argument, set_argument =>
    ast_update_expression_set_argument; operator : UpdateOperator, UpdateOperator,
    operator => ast_update_expression_get_operator, set_operator =>
    ast_update_expression_set_operator; prefix : bool, bool, prefix =>
    ast_update_expression_get_prefix, set_prefix => ast_update_expression_set_prefix;
}
wasm_node! {
    B, AssignmentExpression, assignment_expression => ast_build_assignment_expression;
    left : AssignmentTarget < B >, AssignmentTarget, left =>
    ast_assignment_expression_get_left, set_left => ast_assignment_expression_set_left;
    right : Expr < B >, Expr, right => ast_assignment_expression_get_right, set_right =>
    ast_assignment_expression_set_right; operator : AssignmentOperator,
    AssignmentOperator, operator => ast_assignment_expression_get_operator, set_operator
    => ast_assignment_expression_set_operator;
}
wasm_node! {
    B, VariableDeclaration, variable_declaration => ast_build_variable_declaration; kind
    : VariableKind, VariableKind, kind => ast_variable_declaration_get_kind, set_kind =>
    ast_variable_declaration_set_kind; declarators : SubRange < VariableDeclarator < B >
    >, SubRange < VariableDeclarator >, declarators =>
    ast_variable_declaration_get_declarators, set_declarators =>
    ast_variable_declaration_set_declarators; declare : bool, bool, declare =>
    ast_variable_declaration_get_declare, set_declare =>
    ast_variable_declaration_set_declare;
}
wasm_node! {
    B, VariableDeclarator, variable_declarator => ast_build_variable_declarator; id :
    BindingPattern < B >, BindingPattern, id => ast_variable_declarator_get_id, set_id =>
    ast_variable_declarator_set_id; type_annotation : Option < TsTypeAnnotation < B > >,
    Option < TsTypeAnnotation >, type_annotation =>
    ast_variable_declarator_get_type_annotation, set_type_annotation =>
    ast_variable_declarator_set_type_annotation; init : Option < Expr < B > >, Option <
    Expr >, init => ast_variable_declarator_get_init, set_init =>
    ast_variable_declarator_set_init; definite : bool, bool, definite =>
    ast_variable_declarator_get_definite, set_definite =>
    ast_variable_declarator_set_definite;
}
wasm_node! {
    B, IfStatement, if_statement => ast_build_if_statement; test : Expr < B >, Expr, test
    => ast_if_statement_get_test, set_test => ast_if_statement_set_test; consequent :
    Stmt < B >, Stmt, consequent => ast_if_statement_get_consequent, set_consequent =>
    ast_if_statement_set_consequent; alternate : Option < Stmt < B > >, Option < Stmt >,
    alternate => ast_if_statement_get_alternate, set_alternate =>
    ast_if_statement_set_alternate;
}
wasm_node! {
    B, SwitchStatement, switch_statement => ast_build_switch_statement; discriminant :
    Expr < B >, Expr, discriminant => ast_switch_statement_get_discriminant,
    set_discriminant => ast_switch_statement_set_discriminant; cases : SubRange <
    SwitchCase < B > >, SubRange < SwitchCase >, cases => ast_switch_statement_get_cases,
    set_cases => ast_switch_statement_set_cases;
}
wasm_node! {
    B, SwitchCase, switch_case => ast_build_switch_case; test : Option < Expr < B > >,
    Option < Expr >, test => ast_switch_case_get_test, set_test =>
    ast_switch_case_set_test; consequent : SubRange < Stmt < B > >, SubRange < Stmt >,
    consequent => ast_switch_case_get_consequent, set_consequent =>
    ast_switch_case_set_consequent;
}
wasm_node! {
    B, ForStatement, for_statement => ast_build_for_statement; init : Option <
    ForStatementInit < B > >, Option < ForStatementInit >, init =>
    ast_for_statement_get_init, set_init => ast_for_statement_set_init; test : Option <
    Expr < B > >, Option < Expr >, test => ast_for_statement_get_test, set_test =>
    ast_for_statement_set_test; update : Option < Expr < B > >, Option < Expr >, update
    => ast_for_statement_get_update, set_update => ast_for_statement_set_update; body :
    Stmt < B >, Stmt, body => ast_for_statement_get_body, set_body =>
    ast_for_statement_set_body;
}
wasm_node! {
    B, ForInStatement, for_in_statement => ast_build_for_in_statement; left :
    ForStatementLeft < B >, ForStatementLeft, left => ast_for_in_statement_get_left,
    set_left => ast_for_in_statement_set_left; right : Expr < B >, Expr, right =>
    ast_for_in_statement_get_right, set_right => ast_for_in_statement_set_right; body :
    Stmt < B >, Stmt, body => ast_for_in_statement_get_body, set_body =>
    ast_for_in_statement_set_body;
}
wasm_node! {
    B, ForOfStatement, for_of_statement => ast_build_for_of_statement; left :
    ForStatementLeft < B >, ForStatementLeft, left => ast_for_of_statement_get_left,
    set_left => ast_for_of_statement_set_left; right : Expr < B >, Expr, right =>
    ast_for_of_statement_get_right, set_right => ast_for_of_statement_set_right; body :
    Stmt < B >, Stmt, body => ast_for_of_statement_get_body, set_body =>
    ast_for_of_statement_set_body; r#await : bool, bool, r#await =>
    ast_for_of_statement_get_await, set_await => ast_for_of_statement_set_await;
}
wasm_node! {
    B, TryStatement, try_statement => ast_build_try_statement; block : BlockStatement < B
    >, BlockStatement, block => ast_try_statement_get_block, set_block =>
    ast_try_statement_set_block; handler : Option < CatchClause < B > >, Option <
    CatchClause >, handler => ast_try_statement_get_handler, set_handler =>
    ast_try_statement_set_handler; finalizer : Option < BlockStatement < B > >, Option <
    BlockStatement >, finalizer => ast_try_statement_get_finalizer, set_finalizer =>
    ast_try_statement_set_finalizer;
}
wasm_node! {
    B, CatchClause, catch_clause => ast_build_catch_clause; param : Option <
    BindingPattern < B > >, Option < BindingPattern >, param =>
    ast_catch_clause_get_param, set_param => ast_catch_clause_set_param; type_annotation
    : Option < TsTypeAnnotation < B > >, Option < TsTypeAnnotation >, type_annotation =>
    ast_catch_clause_get_type_annotation, set_type_annotation =>
    ast_catch_clause_set_type_annotation; body : BlockStatement < B >, BlockStatement,
    body => ast_catch_clause_get_body, set_body => ast_catch_clause_set_body;
}
wasm_node! {
    B, BreakStatement, break_statement => ast_build_break_statement; label : Option <
    LabelIdentifier < B > >, Option < LabelIdentifier >, label =>
    ast_break_statement_get_label, set_label => ast_break_statement_set_label;
}
wasm_node! {
    B, ContinueStatement, continue_statement => ast_build_continue_statement; label :
    Option < LabelIdentifier < B > >, Option < LabelIdentifier >, label =>
    ast_continue_statement_get_label, set_label => ast_continue_statement_set_label;
}
wasm_node! {
    B, LabeledStatement, labeled_statement => ast_build_labeled_statement; label :
    LabelIdentifier < B >, LabelIdentifier, label => ast_labeled_statement_get_label,
    set_label => ast_labeled_statement_set_label; body : Stmt < B >, Stmt, body =>
    ast_labeled_statement_get_body, set_body => ast_labeled_statement_set_body;
}
wasm_node! {
    B, ExpressionStatement, expression_statement => ast_build_expression_statement;
    expression : Expr < B >, Expr, expression => ast_expression_statement_get_expression,
    set_expression => ast_expression_statement_set_expression;
}
wasm_node! {
    B, ReturnStatement, return_statement => ast_build_return_statement; argument : Option
    < Expr < B > >, Option < Expr >, argument => ast_return_statement_get_argument,
    set_argument => ast_return_statement_set_argument;
}
wasm_node! {
    B, ThrowStatement, throw_statement => ast_build_throw_statement; argument : Expr < B
    >, Expr, argument => ast_throw_statement_get_argument, set_argument =>
    ast_throw_statement_set_argument;
}
wasm_node! {
    B, DebuggerStatement, debugger_statement => ast_build_debugger_statement;
}
wasm_node! {
    B, EmptyStatement, empty_statement => ast_build_empty_statement;
}
wasm_node! {
    B, Directive, directive => ast_build_directive; expression : StringLiteral < B >,
    StringLiteral, expression => ast_directive_get_expression, set_expression =>
    ast_directive_set_expression; value : AstUtf8 < B >, AstUtf8, value =>
    ast_directive_get_value, set_value => ast_directive_set_value;
}
wasm_node! {
    B, Decorator, decorator => ast_build_decorator; expression : Expr < B >, Expr,
    expression => ast_decorator_get_expression, set_expression =>
    ast_decorator_set_expression;
}
wasm_node! {
    B, Class, class => ast_build_class; class_type : ClassType, ClassType, class_type =>
    ast_class_get_class_type, set_class_type => ast_class_set_class_type; decorators :
    SubRange < Decorator < B > >, SubRange < Decorator >, decorators =>
    ast_class_get_decorators, set_decorators => ast_class_set_decorators; id : Option <
    BindingIdentifier < B > >, Option < BindingIdentifier >, id => ast_class_get_id,
    set_id => ast_class_set_id; type_parameters : Option < TsTypeParameterDeclaration < B
    > >, Option < TsTypeParameterDeclaration >, type_parameters =>
    ast_class_get_type_parameters, set_type_parameters => ast_class_set_type_parameters;
    super_class : Option < Expr < B > >, Option < Expr >, super_class =>
    ast_class_get_super_class, set_super_class => ast_class_set_super_class;
    super_type_arguments : Option < TsTypeParameterInstantiation < B > >, Option <
    TsTypeParameterInstantiation >, super_type_arguments =>
    ast_class_get_super_type_arguments, set_super_type_arguments =>
    ast_class_set_super_type_arguments; implements : SubRange < TsClassImplements < B >
    >, SubRange < TsClassImplements >, implements => ast_class_get_implements,
    set_implements => ast_class_set_implements; body : ClassBody < B >, ClassBody, body
    => ast_class_get_body, set_body => ast_class_set_body; r#abstract : bool, bool,
    r#abstract => ast_class_get_abstract, set_abstract => ast_class_set_abstract; declare
    : bool, bool, declare => ast_class_get_declare, set_declare => ast_class_set_declare;
}
wasm_node! {
    B, ClassBody, class_body => ast_build_class_body; body : SubRange < ClassElement < B
    > >, SubRange < ClassElement >, body => ast_class_body_get_body, set_body =>
    ast_class_body_set_body;
}
wasm_node! {
    B, MethodDefinition, method_definition => ast_build_method_definition; decorators :
    SubRange < Decorator < B > >, SubRange < Decorator >, decorators =>
    ast_method_definition_get_decorators, set_decorators =>
    ast_method_definition_set_decorators; key : PropertyKey < B >, PropertyKey, key =>
    ast_method_definition_get_key, set_key => ast_method_definition_set_key; value :
    Function < B >, Function, value => ast_method_definition_get_value, set_value =>
    ast_method_definition_set_value; kind : MethodDefinitionKind, MethodDefinitionKind,
    kind => ast_method_definition_get_kind, set_kind => ast_method_definition_set_kind;
    computed : bool, bool, computed => ast_method_definition_get_computed, set_computed
    => ast_method_definition_set_computed; r#static : bool, bool, r#static =>
    ast_method_definition_get_static, set_static => ast_method_definition_set_static;
    r#override : bool, bool, r#override => ast_method_definition_get_override,
    set_override => ast_method_definition_set_override; optional : bool, bool, optional
    => ast_method_definition_get_optional, set_optional =>
    ast_method_definition_set_optional; r#abstract : bool, bool, r#abstract =>
    ast_method_definition_get_abstract, set_abstract =>
    ast_method_definition_set_abstract; accessibility : Accessibility, Accessibility,
    accessibility => ast_method_definition_get_accessibility, set_accessibility =>
    ast_method_definition_set_accessibility;
}
wasm_node! {
    B, PropertyDefinition, property_definition => ast_build_property_definition;
    decorators : SubRange < Decorator < B > >, SubRange < Decorator >, decorators =>
    ast_property_definition_get_decorators, set_decorators =>
    ast_property_definition_set_decorators; key : PropertyKey < B >, PropertyKey, key =>
    ast_property_definition_get_key, set_key => ast_property_definition_set_key;
    type_annotation : Option < TsTypeAnnotation < B > >, Option < TsTypeAnnotation >,
    type_annotation => ast_property_definition_get_type_annotation, set_type_annotation
    => ast_property_definition_set_type_annotation; value : Option < Expr < B > >, Option
    < Expr >, value => ast_property_definition_get_value, set_value =>
    ast_property_definition_set_value; computed : bool, bool, computed =>
    ast_property_definition_get_computed, set_computed =>
    ast_property_definition_set_computed; r#static : bool, bool, r#static =>
    ast_property_definition_get_static, set_static => ast_property_definition_set_static;
    accessor : bool, bool, accessor => ast_property_definition_get_accessor, set_accessor
    => ast_property_definition_set_accessor; declare : bool, bool, declare =>
    ast_property_definition_get_declare, set_declare =>
    ast_property_definition_set_declare; r#override : bool, bool, r#override =>
    ast_property_definition_get_override, set_override =>
    ast_property_definition_set_override; optional : bool, bool, optional =>
    ast_property_definition_get_optional, set_optional =>
    ast_property_definition_set_optional; definite : bool, bool, definite =>
    ast_property_definition_get_definite, set_definite =>
    ast_property_definition_set_definite; readonly : bool, bool, readonly =>
    ast_property_definition_get_readonly, set_readonly =>
    ast_property_definition_set_readonly; r#abstract : bool, bool, r#abstract =>
    ast_property_definition_get_abstract, set_abstract =>
    ast_property_definition_set_abstract; accessibility : Accessibility, Accessibility,
    accessibility => ast_property_definition_get_accessibility, set_accessibility =>
    ast_property_definition_set_accessibility;
}
wasm_node! {
    B, StaticBlock, static_block => ast_build_static_block; body : SubRange < Stmt < B >
    >, SubRange < Stmt >, body => ast_static_block_get_body, set_body =>
    ast_static_block_set_body;
}
wasm_node! {
    B, Function, function => ast_build_function; function_type : FunctionType,
    FunctionType, function_type => ast_function_get_function_type, set_function_type =>
    ast_function_set_function_type; id : Option < BindingIdentifier < B > >, Option <
    BindingIdentifier >, id => ast_function_get_id, set_id => ast_function_set_id;
    type_parameters : Option < TsTypeParameterDeclaration < B > >, Option <
    TsTypeParameterDeclaration >, type_parameters => ast_function_get_type_parameters,
    set_type_parameters => ast_function_set_type_parameters; this_param : Option <
    TsThisParameter < B > >, Option < TsThisParameter >, this_param =>
    ast_function_get_this_param, set_this_param => ast_function_set_this_param; params :
    FormalParameters < B >, FormalParameters, params => ast_function_get_params,
    set_params => ast_function_set_params; return_type : Option < TsTypeAnnotation < B >
    >, Option < TsTypeAnnotation >, return_type => ast_function_get_return_type,
    set_return_type => ast_function_set_return_type; body : FunctionBody < B >,
    FunctionBody, body => ast_function_get_body, set_body => ast_function_set_body;
    generator : bool, bool, generator => ast_function_get_generator, set_generator =>
    ast_function_set_generator; r#async : bool, bool, r#async => ast_function_get_async,
    set_async => ast_function_set_async;
}
wasm_node! {
    B, FunctionBody, function_body => ast_build_function_body; directives : SubRange <
    Directive < B > >, SubRange < Directive >, directives =>
    ast_function_body_get_directives, set_directives => ast_function_body_set_directives;
    body : SubRange < Stmt < B > >, SubRange < Stmt >, body =>
    ast_function_body_get_body, set_body => ast_function_body_set_body;
}
wasm_node! {
    B, BlockStatement, block_statement => ast_build_block_statement; body : SubRange <
    Stmt < B > >, SubRange < Stmt >, body => ast_block_statement_get_body, set_body =>
    ast_block_statement_set_body;
}
wasm_node! {
    B, WhileStatement, while_statement => ast_build_while_statement; test : Expr < B >,
    Expr, test => ast_while_statement_get_test, set_test => ast_while_statement_set_test;
    body : Stmt < B >, Stmt, body => ast_while_statement_get_body, set_body =>
    ast_while_statement_set_body;
}
wasm_node! {
    B, DoWhileStatement, do_while_statement => ast_build_do_while_statement; body : Stmt
    < B >, Stmt, body => ast_do_while_statement_get_body, set_body =>
    ast_do_while_statement_set_body; test : Expr < B >, Expr, test =>
    ast_do_while_statement_get_test, set_test => ast_do_while_statement_set_test;
}
wasm_node! {
    B, WithStatement, with_statement => ast_build_with_statement; object : Expr < B >,
    Expr, object => ast_with_statement_get_object, set_object =>
    ast_with_statement_set_object; body : Stmt < B >, Stmt, body =>
    ast_with_statement_get_body, set_body => ast_with_statement_set_body;
}
wasm_node! {
    B, FormalParameters, formal_parameters => ast_build_formal_parameters; items :
    SubRange < FormalParameterItem < B > >, SubRange < FormalParameterItem >, items =>
    ast_formal_parameters_get_items, set_items => ast_formal_parameters_set_items; rest :
    Option < FormalParameterRest < B > >, Option < FormalParameterRest >, rest =>
    ast_formal_parameters_get_rest, set_rest => ast_formal_parameters_set_rest; kind :
    FormalParameterKind, FormalParameterKind, kind => ast_formal_parameters_get_kind,
    set_kind => ast_formal_parameters_set_kind;
}
wasm_node! {
    B, FormalParameter, formal_parameter => ast_build_formal_parameter; decorators :
    SubRange < Decorator < B > >, SubRange < Decorator >, decorators =>
    ast_formal_parameter_get_decorators, set_decorators =>
    ast_formal_parameter_set_decorators; pattern : FormalParameterPattern < B >,
    FormalParameterPattern, pattern => ast_formal_parameter_get_pattern, set_pattern =>
    ast_formal_parameter_set_pattern; type_annotation : Option < TsTypeAnnotation < B >
    >, Option < TsTypeAnnotation >, type_annotation =>
    ast_formal_parameter_get_type_annotation, set_type_annotation =>
    ast_formal_parameter_set_type_annotation; initializer : Option < Expr < B > >, Option
    < Expr >, initializer => ast_formal_parameter_get_initializer, set_initializer =>
    ast_formal_parameter_set_initializer; optional : bool, bool, optional =>
    ast_formal_parameter_get_optional, set_optional => ast_formal_parameter_set_optional;
}
wasm_node! {
    B, FormalParameterRest, formal_parameter_rest => ast_build_formal_parameter_rest;
    decorators : SubRange < Decorator < B > >, SubRange < Decorator >, decorators =>
    ast_formal_parameter_rest_get_decorators, set_decorators =>
    ast_formal_parameter_rest_set_decorators; argument : FormalParameterPattern < B >,
    FormalParameterPattern, argument => ast_formal_parameter_rest_get_argument,
    set_argument => ast_formal_parameter_rest_set_argument; type_annotation : Option <
    TsTypeAnnotation < B > >, Option < TsTypeAnnotation >, type_annotation =>
    ast_formal_parameter_rest_get_type_annotation, set_type_annotation =>
    ast_formal_parameter_rest_set_type_annotation;
}
wasm_node! {
    B, ArrayExpression, array_expression => ast_build_array_expression; elements :
    SubRange < Option < Argument < B > > >, SubRange < Option < Argument > >, elements =>
    ast_array_expression_get_elements, set_elements => ast_array_expression_set_elements;
}
wasm_node! {
    B, ObjectExpression, object_expression => ast_build_object_expression; properties :
    SubRange < ObjectPropertyKind < B > >, SubRange < ObjectPropertyKind >, properties =>
    ast_object_expression_get_properties, set_properties =>
    ast_object_expression_set_properties;
}
wasm_node! {
    B, SpreadElement, spread_element => ast_build_spread_element; argument : Expr < B >,
    Expr, argument => ast_spread_element_get_argument, set_argument =>
    ast_spread_element_set_argument;
}
wasm_node! {
    B, ObjectProperty, object_property => ast_build_object_property; key : PropertyKey <
    B >, PropertyKey, key => ast_object_property_get_key, set_key =>
    ast_object_property_set_key; value : Expr < B >, Expr, value =>
    ast_object_property_get_value, set_value => ast_object_property_set_value; kind :
    PropertyKind, PropertyKind, kind => ast_object_property_get_kind, set_kind =>
    ast_object_property_set_kind; method : bool, bool, method =>
    ast_object_property_get_method, set_method => ast_object_property_set_method;
    shorthand : bool, bool, shorthand => ast_object_property_get_shorthand, set_shorthand
    => ast_object_property_set_shorthand; computed : bool, bool, computed =>
    ast_object_property_get_computed, set_computed => ast_object_property_set_computed;
}
wasm_node! {
    B, ParenthesizedExpression, parenthesized_expression =>
    ast_build_parenthesized_expression; expression : Expr < B >, Expr, expression =>
    ast_parenthesized_expression_get_expression, set_expression =>
    ast_parenthesized_expression_set_expression;
}
wasm_node! {
    B, ArrowFunctionExpression, arrow_function_expression =>
    ast_build_arrow_function_expression; expression : bool, bool, expression =>
    ast_arrow_function_expression_get_expression, set_expression =>
    ast_arrow_function_expression_set_expression; r#async : bool, bool, r#async =>
    ast_arrow_function_expression_get_async, set_async =>
    ast_arrow_function_expression_set_async; type_parameters : Option <
    TsTypeParameterDeclaration < B > >, Option < TsTypeParameterDeclaration >,
    type_parameters => ast_arrow_function_expression_get_type_parameters,
    set_type_parameters => ast_arrow_function_expression_set_type_parameters; params :
    FormalParameters < B >, FormalParameters, params =>
    ast_arrow_function_expression_get_params, set_params =>
    ast_arrow_function_expression_set_params; return_type : Option < TsTypeAnnotation < B
    > >, Option < TsTypeAnnotation >, return_type =>
    ast_arrow_function_expression_get_return_type, set_return_type =>
    ast_arrow_function_expression_set_return_type; body : ArrowFunctionBody < B >,
    ArrowFunctionBody, body => ast_arrow_function_expression_get_body, set_body =>
    ast_arrow_function_expression_set_body;
}
wasm_node! {
    B, SequenceExpression, sequence_expression => ast_build_sequence_expression;
    expressions : SubRange < Expr < B > >, SubRange < Expr >, expressions =>
    ast_sequence_expression_get_expressions, set_expressions =>
    ast_sequence_expression_set_expressions;
}
wasm_node! {
    B, MemberExpression, member_expression => ast_build_member_expression; object : Expr
    < B >, Expr, object => ast_member_expression_get_object, set_object =>
    ast_member_expression_set_object; property : PropertyKey < B >, PropertyKey, property
    => ast_member_expression_get_property, set_property =>
    ast_member_expression_set_property; computed : bool, bool, computed =>
    ast_member_expression_get_computed, set_computed =>
    ast_member_expression_set_computed; optional : bool, bool, optional =>
    ast_member_expression_get_optional, set_optional =>
    ast_member_expression_set_optional;
}
wasm_node! {
    B, CallExpression, call_expression => ast_build_call_expression; callee : Expr < B >,
    Expr, callee => ast_call_expression_get_callee, set_callee =>
    ast_call_expression_set_callee; type_arguments : Option <
    TsTypeParameterInstantiation < B > >, Option < TsTypeParameterInstantiation >,
    type_arguments => ast_call_expression_get_type_arguments, set_type_arguments =>
    ast_call_expression_set_type_arguments; arguments : SubRange < Argument < B > >,
    SubRange < Argument >, arguments => ast_call_expression_get_arguments, set_arguments
    => ast_call_expression_set_arguments; optional : bool, bool, optional =>
    ast_call_expression_get_optional, set_optional => ast_call_expression_set_optional;
    pure : bool, bool, pure => ast_call_expression_get_pure, set_pure =>
    ast_call_expression_set_pure;
}
wasm_node! {
    B, ChainExpression, chain_expression => ast_build_chain_expression; expression : Expr
    < B >, Expr, expression => ast_chain_expression_get_expression, set_expression =>
    ast_chain_expression_set_expression;
}
wasm_node! {
    B, TaggedTemplateExpression, tagged_template_expression =>
    ast_build_tagged_template_expression; tag : Expr < B >, Expr, tag =>
    ast_tagged_template_expression_get_tag, set_tag =>
    ast_tagged_template_expression_set_tag; type_arguments : Option <
    TsTypeParameterInstantiation < B > >, Option < TsTypeParameterInstantiation >,
    type_arguments => ast_tagged_template_expression_get_type_arguments,
    set_type_arguments => ast_tagged_template_expression_set_type_arguments; quasi :
    TemplateLiteral < B >, TemplateLiteral, quasi =>
    ast_tagged_template_expression_get_quasi, set_quasi =>
    ast_tagged_template_expression_set_quasi;
}
wasm_node! {
    B, NewExpression, new_expression => ast_build_new_expression; callee : Expr < B >,
    Expr, callee => ast_new_expression_get_callee, set_callee =>
    ast_new_expression_set_callee; type_arguments : Option < TsTypeParameterInstantiation
    < B > >, Option < TsTypeParameterInstantiation >, type_arguments =>
    ast_new_expression_get_type_arguments, set_type_arguments =>
    ast_new_expression_set_type_arguments; arguments : SubRange < Argument < B > >,
    SubRange < Argument >, arguments => ast_new_expression_get_arguments, set_arguments
    => ast_new_expression_set_arguments;
}
wasm_node! {
    B, AwaitExpression, await_expression => ast_build_await_expression; argument : Expr <
    B >, Expr, argument => ast_await_expression_get_argument, set_argument =>
    ast_await_expression_set_argument;
}
wasm_node! {
    B, YieldExpression, yield_expression => ast_build_yield_expression; argument : Option
    < Expr < B > >, Option < Expr >, argument => ast_yield_expression_get_argument,
    set_argument => ast_yield_expression_set_argument; delegate : bool, bool, delegate =>
    ast_yield_expression_get_delegate, set_delegate => ast_yield_expression_set_delegate;
}
wasm_node! {
    B, MetaProperty, meta_property => ast_build_meta_property; meta : IdentifierName < B
    >, IdentifierName, meta => ast_meta_property_get_meta, set_meta =>
    ast_meta_property_set_meta; property : IdentifierName < B >, IdentifierName, property
    => ast_meta_property_get_property, set_property => ast_meta_property_set_property;
}
wasm_node! {
    B, ImportExpression, import_expression => ast_build_import_expression; source : Expr
    < B >, Expr, source => ast_import_expression_get_source, set_source =>
    ast_import_expression_set_source; options : Option < Expr < B > >, Option < Expr >,
    options => ast_import_expression_get_options, set_options =>
    ast_import_expression_set_options; phase : Option < ImportPhase >, Option <
    ImportPhase >, phase => ast_import_expression_get_phase, set_phase =>
    ast_import_expression_set_phase; sync : bool, bool, sync =>
    ast_import_expression_get_sync, set_sync => ast_import_expression_set_sync;
}
wasm_node! {
    B, ImportDeclaration, import_declaration => ast_build_import_declaration; specifiers
    : SubRange < ImportDeclarationSpecifier < B > >, SubRange <
    ImportDeclarationSpecifier >, specifiers => ast_import_declaration_get_specifiers,
    set_specifiers => ast_import_declaration_set_specifiers; source : StringLiteral < B
    >, StringLiteral, source => ast_import_declaration_get_source, set_source =>
    ast_import_declaration_set_source; attributes : SubRange < ImportAttribute < B > >,
    SubRange < ImportAttribute >, attributes => ast_import_declaration_get_attributes,
    set_attributes => ast_import_declaration_set_attributes; phase : Option < ImportPhase
    >, Option < ImportPhase >, phase => ast_import_declaration_get_phase, set_phase =>
    ast_import_declaration_set_phase; import_kind : ImportOrExportKind,
    ImportOrExportKind, import_kind => ast_import_declaration_get_import_kind,
    set_import_kind => ast_import_declaration_set_import_kind;
}
wasm_node! {
    B, ImportSpecifier, import_specifier => ast_build_import_specifier; imported :
    ModuleExportName < B >, ModuleExportName, imported =>
    ast_import_specifier_get_imported, set_imported => ast_import_specifier_set_imported;
    local : BindingIdentifier < B >, BindingIdentifier, local =>
    ast_import_specifier_get_local, set_local => ast_import_specifier_set_local;
    import_kind : ImportOrExportKind, ImportOrExportKind, import_kind =>
    ast_import_specifier_get_import_kind, set_import_kind =>
    ast_import_specifier_set_import_kind;
}
wasm_node! {
    B, ImportDefaultSpecifier, import_default_specifier =>
    ast_build_import_default_specifier; local : BindingIdentifier < B >,
    BindingIdentifier, local => ast_import_default_specifier_get_local, set_local =>
    ast_import_default_specifier_set_local;
}
wasm_node! {
    B, ImportNamespaceSpecifier, import_namespace_specifier =>
    ast_build_import_namespace_specifier; local : BindingIdentifier < B >,
    BindingIdentifier, local => ast_import_namespace_specifier_get_local, set_local =>
    ast_import_namespace_specifier_set_local;
}
wasm_node! {
    B, ImportAttribute, import_attribute => ast_build_import_attribute; key :
    ModuleExportName < B >, ModuleExportName, key => ast_import_attribute_get_key,
    set_key => ast_import_attribute_set_key; value : StringLiteral < B >, StringLiteral,
    value => ast_import_attribute_get_value, set_value => ast_import_attribute_set_value;
}
wasm_node! {
    B, ExportNamedDeclaration, export_named_declaration =>
    ast_build_export_named_declaration; declaration : Option < Decl < B > >, Option <
    Decl >, declaration => ast_export_named_declaration_get_declaration, set_declaration
    => ast_export_named_declaration_set_declaration; specifiers : SubRange <
    ExportSpecifier < B > >, SubRange < ExportSpecifier >, specifiers =>
    ast_export_named_declaration_get_specifiers, set_specifiers =>
    ast_export_named_declaration_set_specifiers; source : Option < StringLiteral < B > >,
    Option < StringLiteral >, source => ast_export_named_declaration_get_source,
    set_source => ast_export_named_declaration_set_source; attributes : SubRange <
    ImportAttribute < B > >, SubRange < ImportAttribute >, attributes =>
    ast_export_named_declaration_get_attributes, set_attributes =>
    ast_export_named_declaration_set_attributes; export_kind : ImportOrExportKind,
    ImportOrExportKind, export_kind => ast_export_named_declaration_get_export_kind,
    set_export_kind => ast_export_named_declaration_set_export_kind;
}
wasm_node! {
    B, ExportDefaultDeclaration, export_default_declaration =>
    ast_build_export_default_declaration; declaration : ExportDefaultDeclarationKind < B
    >, ExportDefaultDeclarationKind, declaration =>
    ast_export_default_declaration_get_declaration, set_declaration =>
    ast_export_default_declaration_set_declaration;
}
wasm_node! {
    B, ExportAllDeclaration, export_all_declaration => ast_build_export_all_declaration;
    exported : Option < ModuleExportName < B > >, Option < ModuleExportName >, exported
    => ast_export_all_declaration_get_exported, set_exported =>
    ast_export_all_declaration_set_exported; source : StringLiteral < B >, StringLiteral,
    source => ast_export_all_declaration_get_source, set_source =>
    ast_export_all_declaration_set_source; attributes : SubRange < ImportAttribute < B >
    >, SubRange < ImportAttribute >, attributes =>
    ast_export_all_declaration_get_attributes, set_attributes =>
    ast_export_all_declaration_set_attributes; export_kind : ImportOrExportKind,
    ImportOrExportKind, export_kind => ast_export_all_declaration_get_export_kind,
    set_export_kind => ast_export_all_declaration_set_export_kind;
}
wasm_node! {
    B, ExportSpecifier, export_specifier => ast_build_export_specifier; local :
    ModuleExportName < B >, ModuleExportName, local => ast_export_specifier_get_local,
    set_local => ast_export_specifier_set_local; exported : ModuleExportName < B >,
    ModuleExportName, exported => ast_export_specifier_get_exported, set_exported =>
    ast_export_specifier_set_exported; export_kind : ImportOrExportKind,
    ImportOrExportKind, export_kind => ast_export_specifier_get_export_kind,
    set_export_kind => ast_export_specifier_set_export_kind;
}
wasm_node! {
    B, Hashbang, hashbang => ast_build_hashbang; value : AstUtf8 < B >, AstUtf8, value =>
    ast_hashbang_get_value, set_value => ast_hashbang_set_value;
}
wasm_node! {
    B, TsFunction, ts_function => ast_build_ts_function; id : Option < BindingIdentifier
    < B > >, Option < BindingIdentifier >, id => ast_ts_function_get_id, set_id =>
    ast_ts_function_set_id; type_parameters : Option < TsTypeParameterDeclaration < B >
    >, Option < TsTypeParameterDeclaration >, type_parameters =>
    ast_ts_function_get_type_parameters, set_type_parameters =>
    ast_ts_function_set_type_parameters; this_param : Option < TsThisParameter < B > >,
    Option < TsThisParameter >, this_param => ast_ts_function_get_this_param,
    set_this_param => ast_ts_function_set_this_param; params : FormalParameters < B >,
    FormalParameters, params => ast_ts_function_get_params, set_params =>
    ast_ts_function_set_params; return_type : Option < TsTypeAnnotation < B > >, Option <
    TsTypeAnnotation >, return_type => ast_ts_function_get_return_type, set_return_type
    => ast_ts_function_set_return_type; generator : bool, bool, generator =>
    ast_ts_function_get_generator, set_generator => ast_ts_function_set_generator;
    r#async : bool, bool, r#async => ast_ts_function_get_async, set_async =>
    ast_ts_function_set_async; declare : bool, bool, declare =>
    ast_ts_function_get_declare, set_declare => ast_ts_function_set_declare;
}
wasm_node! {
    B, TsMethodDefinition, ts_method_definition => ast_build_ts_method_definition;
    decorators : SubRange < Decorator < B > >, SubRange < Decorator >, decorators =>
    ast_ts_method_definition_get_decorators, set_decorators =>
    ast_ts_method_definition_set_decorators; key : PropertyKey < B >, PropertyKey, key =>
    ast_ts_method_definition_get_key, set_key => ast_ts_method_definition_set_key; value
    : TsFunction < B >, TsFunction, value => ast_ts_method_definition_get_value,
    set_value => ast_ts_method_definition_set_value; kind : MethodDefinitionKind,
    MethodDefinitionKind, kind => ast_ts_method_definition_get_kind, set_kind =>
    ast_ts_method_definition_set_kind; computed : bool, bool, computed =>
    ast_ts_method_definition_get_computed, set_computed =>
    ast_ts_method_definition_set_computed; r#static : bool, bool, r#static =>
    ast_ts_method_definition_get_static, set_static =>
    ast_ts_method_definition_set_static; r#override : bool, bool, r#override =>
    ast_ts_method_definition_get_override, set_override =>
    ast_ts_method_definition_set_override; optional : bool, bool, optional =>
    ast_ts_method_definition_get_optional, set_optional =>
    ast_ts_method_definition_set_optional; r#abstract : bool, bool, r#abstract =>
    ast_ts_method_definition_get_abstract, set_abstract =>
    ast_ts_method_definition_set_abstract; accessibility : Accessibility, Accessibility,
    accessibility => ast_ts_method_definition_get_accessibility, set_accessibility =>
    ast_ts_method_definition_set_accessibility;
}
wasm_node! {
    B, TsTypeAnnotation, ts_type_annotation => ast_build_ts_type_annotation;
    type_annotation : TsType < B >, TsType, type_annotation =>
    ast_ts_type_annotation_get_type_annotation, set_type_annotation =>
    ast_ts_type_annotation_set_type_annotation;
}
wasm_node! {
    B, TsAnyKeyword, ts_any_keyword => ast_build_ts_any_keyword;
}
wasm_node! {
    B, TsUnknownKeyword, ts_unknown_keyword => ast_build_ts_unknown_keyword;
}
wasm_node! {
    B, TsNeverKeyword, ts_never_keyword => ast_build_ts_never_keyword;
}
wasm_node! {
    B, TsVoidKeyword, ts_void_keyword => ast_build_ts_void_keyword;
}
wasm_node! {
    B, TsNullKeyword, ts_null_keyword => ast_build_ts_null_keyword;
}
wasm_node! {
    B, TsUndefinedKeyword, ts_undefined_keyword => ast_build_ts_undefined_keyword;
}
wasm_node! {
    B, TsStringKeyword, ts_string_keyword => ast_build_ts_string_keyword;
}
wasm_node! {
    B, TsNumberKeyword, ts_number_keyword => ast_build_ts_number_keyword;
}
wasm_node! {
    B, TsBigIntKeyword, ts_big_int_keyword => ast_build_ts_big_int_keyword;
}
wasm_node! {
    B, TsBooleanKeyword, ts_boolean_keyword => ast_build_ts_boolean_keyword;
}
wasm_node! {
    B, TsSymbolKeyword, ts_symbol_keyword => ast_build_ts_symbol_keyword;
}
wasm_node! {
    B, TsObjectKeyword, ts_object_keyword => ast_build_ts_object_keyword;
}
wasm_node! {
    B, TsIntrinsicKeyword, ts_intrinsic_keyword => ast_build_ts_intrinsic_keyword;
}
wasm_node! {
    B, TsThisType, ts_this_type => ast_build_ts_this_type;
}
wasm_node! {
    B, TsTypeReference, ts_type_reference => ast_build_ts_type_reference; type_name :
    TsTypeName < B >, TsTypeName, type_name => ast_ts_type_reference_get_type_name,
    set_type_name => ast_ts_type_reference_set_type_name; type_arguments : Option <
    TsTypeParameterInstantiation < B > >, Option < TsTypeParameterInstantiation >,
    type_arguments => ast_ts_type_reference_get_type_arguments, set_type_arguments =>
    ast_ts_type_reference_set_type_arguments;
}
wasm_node! {
    B, TsQualifiedName, ts_qualified_name => ast_build_ts_qualified_name; left :
    TsQualifiedNameLeft < B >, TsQualifiedNameLeft, left =>
    ast_ts_qualified_name_get_left, set_left => ast_ts_qualified_name_set_left; right :
    IdentifierName < B >, IdentifierName, right => ast_ts_qualified_name_get_right,
    set_right => ast_ts_qualified_name_set_right;
}
wasm_node! {
    B, TsTypeQuery, ts_type_query => ast_build_ts_type_query; expr_name :
    TsTypeQueryExprName < B >, TsTypeQueryExprName, expr_name =>
    ast_ts_type_query_get_expr_name, set_expr_name => ast_ts_type_query_set_expr_name;
    type_arguments : Option < TsTypeParameterInstantiation < B > >, Option <
    TsTypeParameterInstantiation >, type_arguments =>
    ast_ts_type_query_get_type_arguments, set_type_arguments =>
    ast_ts_type_query_set_type_arguments;
}
wasm_node! {
    B, TsImportType, ts_import_type => ast_build_ts_import_type; source : StringLiteral <
    B >, StringLiteral, source => ast_ts_import_type_get_source, set_source =>
    ast_ts_import_type_set_source; options : Option < Expr < B > >, Option < Expr >,
    options => ast_ts_import_type_get_options, set_options =>
    ast_ts_import_type_set_options; qualifier : Option < TsImportTypeQualifier < B > >,
    Option < TsImportTypeQualifier >, qualifier => ast_ts_import_type_get_qualifier,
    set_qualifier => ast_ts_import_type_set_qualifier; type_arguments : Option <
    TsTypeParameterInstantiation < B > >, Option < TsTypeParameterInstantiation >,
    type_arguments => ast_ts_import_type_get_type_arguments, set_type_arguments =>
    ast_ts_import_type_set_type_arguments;
}
wasm_node! {
    B, TsTypeParameter, ts_type_parameter => ast_build_ts_type_parameter; name :
    BindingIdentifier < B >, BindingIdentifier, name => ast_ts_type_parameter_get_name,
    set_name => ast_ts_type_parameter_set_name; constraint : Option < TsType < B > >,
    Option < TsType >, constraint => ast_ts_type_parameter_get_constraint, set_constraint
    => ast_ts_type_parameter_set_constraint; default : Option < TsType < B > >, Option <
    TsType >, default => ast_ts_type_parameter_get_default, set_default =>
    ast_ts_type_parameter_set_default; r#in : bool, bool, r#in =>
    ast_ts_type_parameter_get_in, set_in => ast_ts_type_parameter_set_in; out : bool,
    bool, out => ast_ts_type_parameter_get_out, set_out => ast_ts_type_parameter_set_out;
    r#const : bool, bool, r#const => ast_ts_type_parameter_get_const, set_const =>
    ast_ts_type_parameter_set_const;
}
wasm_node! {
    B, TsTypeParameterDeclaration, ts_type_parameter_declaration =>
    ast_build_ts_type_parameter_declaration; params : SubRange < TsTypeParameter < B > >,
    SubRange < TsTypeParameter >, params => ast_ts_type_parameter_declaration_get_params,
    set_params => ast_ts_type_parameter_declaration_set_params;
}
wasm_node! {
    B, TsTypeParameterInstantiation, ts_type_parameter_instantiation =>
    ast_build_ts_type_parameter_instantiation; params : SubRange < TsType < B > >,
    SubRange < TsType >, params => ast_ts_type_parameter_instantiation_get_params,
    set_params => ast_ts_type_parameter_instantiation_set_params;
}
wasm_node! {
    B, TsLiteralType, ts_literal_type => ast_build_ts_literal_type; literal : TsLiteral <
    B >, TsLiteral, literal => ast_ts_literal_type_get_literal, set_literal =>
    ast_ts_literal_type_set_literal;
}
wasm_node! {
    B, TsTemplateLiteralType, ts_template_literal_type =>
    ast_build_ts_template_literal_type; quasis : SubRange < TemplateElement < B > >,
    SubRange < TemplateElement >, quasis => ast_ts_template_literal_type_get_quasis,
    set_quasis => ast_ts_template_literal_type_set_quasis; types : SubRange < TsType < B
    > >, SubRange < TsType >, types => ast_ts_template_literal_type_get_types, set_types
    => ast_ts_template_literal_type_set_types;
}
wasm_node! {
    B, TsArrayType, ts_array_type => ast_build_ts_array_type; element_type : TsType < B
    >, TsType, element_type => ast_ts_array_type_get_element_type, set_element_type =>
    ast_ts_array_type_set_element_type;
}
wasm_node! {
    B, TsIndexedAccessType, ts_indexed_access_type => ast_build_ts_indexed_access_type;
    object_type : TsType < B >, TsType, object_type =>
    ast_ts_indexed_access_type_get_object_type, set_object_type =>
    ast_ts_indexed_access_type_set_object_type; index_type : TsType < B >, TsType,
    index_type => ast_ts_indexed_access_type_get_index_type, set_index_type =>
    ast_ts_indexed_access_type_set_index_type;
}
wasm_node! {
    B, TsTupleType, ts_tuple_type => ast_build_ts_tuple_type; element_types : SubRange <
    TsTupleElement < B > >, SubRange < TsTupleElement >, element_types =>
    ast_ts_tuple_type_get_element_types, set_element_types =>
    ast_ts_tuple_type_set_element_types;
}
wasm_node! {
    B, TsNamedTupleMember, ts_named_tuple_member => ast_build_ts_named_tuple_member;
    label : IdentifierName < B >, IdentifierName, label =>
    ast_ts_named_tuple_member_get_label, set_label =>
    ast_ts_named_tuple_member_set_label; element_type : TsType < B >, TsType,
    element_type => ast_ts_named_tuple_member_get_element_type, set_element_type =>
    ast_ts_named_tuple_member_set_element_type; optional : bool, bool, optional =>
    ast_ts_named_tuple_member_get_optional, set_optional =>
    ast_ts_named_tuple_member_set_optional;
}
wasm_node! {
    B, TsOptionalType, ts_optional_type => ast_build_ts_optional_type; type_annotation :
    TsType < B >, TsType, type_annotation => ast_ts_optional_type_get_type_annotation,
    set_type_annotation => ast_ts_optional_type_set_type_annotation;
}
wasm_node! {
    B, TsRestType, ts_rest_type => ast_build_ts_rest_type; type_annotation :
    TsTupleElement < B >, TsTupleElement, type_annotation =>
    ast_ts_rest_type_get_type_annotation, set_type_annotation =>
    ast_ts_rest_type_set_type_annotation;
}
wasm_node! {
    B, TsJsDocNullableType, ts_js_doc_nullable_type => ast_build_ts_js_doc_nullable_type;
    type_annotation : TsType < B >, TsType, type_annotation =>
    ast_ts_js_doc_nullable_type_get_type_annotation, set_type_annotation =>
    ast_ts_js_doc_nullable_type_set_type_annotation; postfix : bool, bool, postfix =>
    ast_ts_js_doc_nullable_type_get_postfix, set_postfix =>
    ast_ts_js_doc_nullable_type_set_postfix;
}
wasm_node! {
    B, TsJsDocNonNullableType, ts_js_doc_non_nullable_type =>
    ast_build_ts_js_doc_non_nullable_type; type_annotation : TsType < B >, TsType,
    type_annotation => ast_ts_js_doc_non_nullable_type_get_type_annotation,
    set_type_annotation => ast_ts_js_doc_non_nullable_type_set_type_annotation; postfix :
    bool, bool, postfix => ast_ts_js_doc_non_nullable_type_get_postfix, set_postfix =>
    ast_ts_js_doc_non_nullable_type_set_postfix;
}
wasm_node! {
    B, TsJsDocUnknownType, ts_js_doc_unknown_type => ast_build_ts_js_doc_unknown_type;
}
wasm_node! {
    B, TsUnionType, ts_union_type => ast_build_ts_union_type; types : SubRange < TsType <
    B > >, SubRange < TsType >, types => ast_ts_union_type_get_types, set_types =>
    ast_ts_union_type_set_types;
}
wasm_node! {
    B, TsIntersectionType, ts_intersection_type => ast_build_ts_intersection_type; types
    : SubRange < TsType < B > >, SubRange < TsType >, types =>
    ast_ts_intersection_type_get_types, set_types => ast_ts_intersection_type_set_types;
}
wasm_node! {
    B, TsConditionalType, ts_conditional_type => ast_build_ts_conditional_type;
    check_type : TsType < B >, TsType, check_type =>
    ast_ts_conditional_type_get_check_type, set_check_type =>
    ast_ts_conditional_type_set_check_type; extends_type : TsType < B >, TsType,
    extends_type => ast_ts_conditional_type_get_extends_type, set_extends_type =>
    ast_ts_conditional_type_set_extends_type; true_type : TsType < B >, TsType, true_type
    => ast_ts_conditional_type_get_true_type, set_true_type =>
    ast_ts_conditional_type_set_true_type; false_type : TsType < B >, TsType, false_type
    => ast_ts_conditional_type_get_false_type, set_false_type =>
    ast_ts_conditional_type_set_false_type;
}
wasm_node! {
    B, TsInferType, ts_infer_type => ast_build_ts_infer_type; type_parameter :
    TsTypeParameter < B >, TsTypeParameter, type_parameter =>
    ast_ts_infer_type_get_type_parameter, set_type_parameter =>
    ast_ts_infer_type_set_type_parameter;
}
wasm_node! {
    B, TsTypeOperator, ts_type_operator => ast_build_ts_type_operator; operator :
    TsTypeOperatorKind, TsTypeOperatorKind, operator =>
    ast_ts_type_operator_get_operator, set_operator => ast_ts_type_operator_set_operator;
    type_annotation : TsType < B >, TsType, type_annotation =>
    ast_ts_type_operator_get_type_annotation, set_type_annotation =>
    ast_ts_type_operator_set_type_annotation;
}
wasm_node! {
    B, TsParenthesizedType, ts_parenthesized_type => ast_build_ts_parenthesized_type;
    type_annotation : TsType < B >, TsType, type_annotation =>
    ast_ts_parenthesized_type_get_type_annotation, set_type_annotation =>
    ast_ts_parenthesized_type_set_type_annotation;
}
wasm_node! {
    B, TsFunctionType, ts_function_type => ast_build_ts_function_type; type_parameters :
    Option < TsTypeParameterDeclaration < B > >, Option < TsTypeParameterDeclaration >,
    type_parameters => ast_ts_function_type_get_type_parameters, set_type_parameters =>
    ast_ts_function_type_set_type_parameters; this_param : Option < TsThisParameter < B >
    >, Option < TsThisParameter >, this_param => ast_ts_function_type_get_this_param,
    set_this_param => ast_ts_function_type_set_this_param; params : FormalParameters < B
    >, FormalParameters, params => ast_ts_function_type_get_params, set_params =>
    ast_ts_function_type_set_params; return_type : TsTypeAnnotation < B >,
    TsTypeAnnotation, return_type => ast_ts_function_type_get_return_type,
    set_return_type => ast_ts_function_type_set_return_type;
}
wasm_node! {
    B, TsConstructorType, ts_constructor_type => ast_build_ts_constructor_type;
    type_parameters : Option < TsTypeParameterDeclaration < B > >, Option <
    TsTypeParameterDeclaration >, type_parameters =>
    ast_ts_constructor_type_get_type_parameters, set_type_parameters =>
    ast_ts_constructor_type_set_type_parameters; params : FormalParameters < B >,
    FormalParameters, params => ast_ts_constructor_type_get_params, set_params =>
    ast_ts_constructor_type_set_params; return_type : TsTypeAnnotation < B >,
    TsTypeAnnotation, return_type => ast_ts_constructor_type_get_return_type,
    set_return_type => ast_ts_constructor_type_set_return_type; r#abstract : bool, bool,
    r#abstract => ast_ts_constructor_type_get_abstract, set_abstract =>
    ast_ts_constructor_type_set_abstract;
}
wasm_node! {
    B, TsTypePredicate, ts_type_predicate => ast_build_ts_type_predicate; parameter_name
    : TsTypePredicateName < B >, TsTypePredicateName, parameter_name =>
    ast_ts_type_predicate_get_parameter_name, set_parameter_name =>
    ast_ts_type_predicate_set_parameter_name; type_annotation : Option < TsTypeAnnotation
    < B > >, Option < TsTypeAnnotation >, type_annotation =>
    ast_ts_type_predicate_get_type_annotation, set_type_annotation =>
    ast_ts_type_predicate_set_type_annotation; asserts : bool, bool, asserts =>
    ast_ts_type_predicate_get_asserts, set_asserts => ast_ts_type_predicate_set_asserts;
}
wasm_node! {
    B, TsTypeLiteral, ts_type_literal => ast_build_ts_type_literal; members : SubRange <
    TsTypeElement < B > >, SubRange < TsTypeElement >, members =>
    ast_ts_type_literal_get_members, set_members => ast_ts_type_literal_set_members;
}
wasm_node! {
    B, TsMappedType, ts_mapped_type => ast_build_ts_mapped_type; key : BindingIdentifier
    < B >, BindingIdentifier, key => ast_ts_mapped_type_get_key, set_key =>
    ast_ts_mapped_type_set_key; constraint : TsType < B >, TsType, constraint =>
    ast_ts_mapped_type_get_constraint, set_constraint =>
    ast_ts_mapped_type_set_constraint; name_type : Option < TsType < B > >, Option <
    TsType >, name_type => ast_ts_mapped_type_get_name_type, set_name_type =>
    ast_ts_mapped_type_set_name_type; type_annotation : Option < TsType < B > >, Option <
    TsType >, type_annotation => ast_ts_mapped_type_get_type_annotation,
    set_type_annotation => ast_ts_mapped_type_set_type_annotation; optional :
    TsMappedTypeModifier, TsMappedTypeModifier, optional =>
    ast_ts_mapped_type_get_optional, set_optional => ast_ts_mapped_type_set_optional;
    readonly : TsMappedTypeModifier, TsMappedTypeModifier, readonly =>
    ast_ts_mapped_type_get_readonly, set_readonly => ast_ts_mapped_type_set_readonly;
}
wasm_node! {
    B, TsPropertySignature, ts_property_signature => ast_build_ts_property_signature; key
    : PropertyKey < B >, PropertyKey, key => ast_ts_property_signature_get_key, set_key
    => ast_ts_property_signature_set_key; type_annotation : Option < TsTypeAnnotation < B
    > >, Option < TsTypeAnnotation >, type_annotation =>
    ast_ts_property_signature_get_type_annotation, set_type_annotation =>
    ast_ts_property_signature_set_type_annotation; computed : bool, bool, computed =>
    ast_ts_property_signature_get_computed, set_computed =>
    ast_ts_property_signature_set_computed; optional : bool, bool, optional =>
    ast_ts_property_signature_get_optional, set_optional =>
    ast_ts_property_signature_set_optional; readonly : bool, bool, readonly =>
    ast_ts_property_signature_get_readonly, set_readonly =>
    ast_ts_property_signature_set_readonly;
}
wasm_node! {
    B, TsMethodSignature, ts_method_signature => ast_build_ts_method_signature; key :
    PropertyKey < B >, PropertyKey, key => ast_ts_method_signature_get_key, set_key =>
    ast_ts_method_signature_set_key; type_parameters : Option <
    TsTypeParameterDeclaration < B > >, Option < TsTypeParameterDeclaration >,
    type_parameters => ast_ts_method_signature_get_type_parameters, set_type_parameters
    => ast_ts_method_signature_set_type_parameters; this_param : Option < TsThisParameter
    < B > >, Option < TsThisParameter >, this_param =>
    ast_ts_method_signature_get_this_param, set_this_param =>
    ast_ts_method_signature_set_this_param; params : FormalParameters < B >,
    FormalParameters, params => ast_ts_method_signature_get_params, set_params =>
    ast_ts_method_signature_set_params; return_type : Option < TsTypeAnnotation < B > >,
    Option < TsTypeAnnotation >, return_type => ast_ts_method_signature_get_return_type,
    set_return_type => ast_ts_method_signature_set_return_type; kind :
    TsMethodSignatureKind, TsMethodSignatureKind, kind =>
    ast_ts_method_signature_get_kind, set_kind => ast_ts_method_signature_set_kind;
    computed : bool, bool, computed => ast_ts_method_signature_get_computed, set_computed
    => ast_ts_method_signature_set_computed; optional : bool, bool, optional =>
    ast_ts_method_signature_get_optional, set_optional =>
    ast_ts_method_signature_set_optional;
}
wasm_node! {
    B, TsCallSignatureDeclaration, ts_call_signature_declaration =>
    ast_build_ts_call_signature_declaration; type_parameters : Option <
    TsTypeParameterDeclaration < B > >, Option < TsTypeParameterDeclaration >,
    type_parameters => ast_ts_call_signature_declaration_get_type_parameters,
    set_type_parameters => ast_ts_call_signature_declaration_set_type_parameters;
    this_param : Option < TsThisParameter < B > >, Option < TsThisParameter >, this_param
    => ast_ts_call_signature_declaration_get_this_param, set_this_param =>
    ast_ts_call_signature_declaration_set_this_param; params : FormalParameters < B >,
    FormalParameters, params => ast_ts_call_signature_declaration_get_params, set_params
    => ast_ts_call_signature_declaration_set_params; return_type : Option <
    TsTypeAnnotation < B > >, Option < TsTypeAnnotation >, return_type =>
    ast_ts_call_signature_declaration_get_return_type, set_return_type =>
    ast_ts_call_signature_declaration_set_return_type;
}
wasm_node! {
    B, TsConstructSignatureDeclaration, ts_construct_signature_declaration =>
    ast_build_ts_construct_signature_declaration; type_parameters : Option <
    TsTypeParameterDeclaration < B > >, Option < TsTypeParameterDeclaration >,
    type_parameters => ast_ts_construct_signature_declaration_get_type_parameters,
    set_type_parameters => ast_ts_construct_signature_declaration_set_type_parameters;
    params : FormalParameters < B >, FormalParameters, params =>
    ast_ts_construct_signature_declaration_get_params, set_params =>
    ast_ts_construct_signature_declaration_set_params; return_type : Option <
    TsTypeAnnotation < B > >, Option < TsTypeAnnotation >, return_type =>
    ast_ts_construct_signature_declaration_get_return_type, set_return_type =>
    ast_ts_construct_signature_declaration_set_return_type;
}
wasm_node! {
    B, TsIndexSignature, ts_index_signature => ast_build_ts_index_signature; parameters :
    SubRange < TsIndexSignatureParameter < B > >, SubRange < TsIndexSignatureParameter >,
    parameters => ast_ts_index_signature_get_parameters, set_parameters =>
    ast_ts_index_signature_set_parameters; type_annotation : TsTypeAnnotation < B >,
    TsTypeAnnotation, type_annotation => ast_ts_index_signature_get_type_annotation,
    set_type_annotation => ast_ts_index_signature_set_type_annotation; readonly : bool,
    bool, readonly => ast_ts_index_signature_get_readonly, set_readonly =>
    ast_ts_index_signature_set_readonly; r#static : bool, bool, r#static =>
    ast_ts_index_signature_get_static, set_static => ast_ts_index_signature_set_static;
}
wasm_node! {
    B, TsTypeAliasDeclaration, ts_type_alias_declaration =>
    ast_build_ts_type_alias_declaration; id : BindingIdentifier < B >, BindingIdentifier,
    id => ast_ts_type_alias_declaration_get_id, set_id =>
    ast_ts_type_alias_declaration_set_id; type_parameters : Option <
    TsTypeParameterDeclaration < B > >, Option < TsTypeParameterDeclaration >,
    type_parameters => ast_ts_type_alias_declaration_get_type_parameters,
    set_type_parameters => ast_ts_type_alias_declaration_set_type_parameters;
    type_annotation : TsType < B >, TsType, type_annotation =>
    ast_ts_type_alias_declaration_get_type_annotation, set_type_annotation =>
    ast_ts_type_alias_declaration_set_type_annotation; declare : bool, bool, declare =>
    ast_ts_type_alias_declaration_get_declare, set_declare =>
    ast_ts_type_alias_declaration_set_declare;
}
wasm_node! {
    B, TsInterfaceDeclaration, ts_interface_declaration =>
    ast_build_ts_interface_declaration; id : BindingIdentifier < B >, BindingIdentifier,
    id => ast_ts_interface_declaration_get_id, set_id =>
    ast_ts_interface_declaration_set_id; type_parameters : Option <
    TsTypeParameterDeclaration < B > >, Option < TsTypeParameterDeclaration >,
    type_parameters => ast_ts_interface_declaration_get_type_parameters,
    set_type_parameters => ast_ts_interface_declaration_set_type_parameters; extends :
    SubRange < TsInterfaceHeritage < B > >, SubRange < TsInterfaceHeritage >, extends =>
    ast_ts_interface_declaration_get_extends, set_extends =>
    ast_ts_interface_declaration_set_extends; body : TsInterfaceBody < B >,
    TsInterfaceBody, body => ast_ts_interface_declaration_get_body, set_body =>
    ast_ts_interface_declaration_set_body; declare : bool, bool, declare =>
    ast_ts_interface_declaration_get_declare, set_declare =>
    ast_ts_interface_declaration_set_declare;
}
wasm_node! {
    B, TsInterfaceBody, ts_interface_body => ast_build_ts_interface_body; body : SubRange
    < TsTypeElement < B > >, SubRange < TsTypeElement >, body =>
    ast_ts_interface_body_get_body, set_body => ast_ts_interface_body_set_body;
}
wasm_node! {
    B, TsInterfaceHeritage, ts_interface_heritage => ast_build_ts_interface_heritage;
    expression : Expr < B >, Expr, expression =>
    ast_ts_interface_heritage_get_expression, set_expression =>
    ast_ts_interface_heritage_set_expression; type_arguments : Option <
    TsTypeParameterInstantiation < B > >, Option < TsTypeParameterInstantiation >,
    type_arguments => ast_ts_interface_heritage_get_type_arguments, set_type_arguments =>
    ast_ts_interface_heritage_set_type_arguments;
}
wasm_node! {
    B, TsClassImplements, ts_class_implements => ast_build_ts_class_implements;
    expression : Expr < B >, Expr, expression => ast_ts_class_implements_get_expression,
    set_expression => ast_ts_class_implements_set_expression; type_arguments : Option <
    TsTypeParameterInstantiation < B > >, Option < TsTypeParameterInstantiation >,
    type_arguments => ast_ts_class_implements_get_type_arguments, set_type_arguments =>
    ast_ts_class_implements_set_type_arguments;
}
wasm_node! {
    B, TsEnumDeclaration, ts_enum_declaration => ast_build_ts_enum_declaration; id :
    BindingIdentifier < B >, BindingIdentifier, id => ast_ts_enum_declaration_get_id,
    set_id => ast_ts_enum_declaration_set_id; body : TsEnumBody < B >, TsEnumBody, body
    => ast_ts_enum_declaration_get_body, set_body => ast_ts_enum_declaration_set_body;
    is_const : bool, bool, is_const => ast_ts_enum_declaration_get_is_const, set_is_const
    => ast_ts_enum_declaration_set_is_const; declare : bool, bool, declare =>
    ast_ts_enum_declaration_get_declare, set_declare =>
    ast_ts_enum_declaration_set_declare;
}
wasm_node! {
    B, TsEnumBody, ts_enum_body => ast_build_ts_enum_body; members : SubRange <
    TsEnumMember < B > >, SubRange < TsEnumMember >, members =>
    ast_ts_enum_body_get_members, set_members => ast_ts_enum_body_set_members;
}
wasm_node! {
    B, TsEnumMember, ts_enum_member => ast_build_ts_enum_member; id : TsEnumMemberName <
    B >, TsEnumMemberName, id => ast_ts_enum_member_get_id, set_id =>
    ast_ts_enum_member_set_id; initializer : Option < Expr < B > >, Option < Expr >,
    initializer => ast_ts_enum_member_get_initializer, set_initializer =>
    ast_ts_enum_member_set_initializer; computed : bool, bool, computed =>
    ast_ts_enum_member_get_computed, set_computed => ast_ts_enum_member_set_computed;
}
wasm_node! {
    B, TsModuleDeclaration, ts_module_declaration => ast_build_ts_module_declaration; id
    : TsModuleName < B >, TsModuleName, id => ast_ts_module_declaration_get_id, set_id =>
    ast_ts_module_declaration_set_id; attributes : Option < TsTypeLiteral < B > >, Option
    < TsTypeLiteral >, attributes => ast_ts_module_declaration_get_attributes,
    set_attributes => ast_ts_module_declaration_set_attributes; body : Option <
    TsModuleBody < B > >, Option < TsModuleBody >, body =>
    ast_ts_module_declaration_get_body, set_body => ast_ts_module_declaration_set_body;
    kind : TsModuleDeclarationKind, TsModuleDeclarationKind, kind =>
    ast_ts_module_declaration_get_kind, set_kind => ast_ts_module_declaration_set_kind;
    declare : bool, bool, declare => ast_ts_module_declaration_get_declare, set_declare
    => ast_ts_module_declaration_set_declare;
}
wasm_node! {
    B, TsModuleBlock, ts_module_block => ast_build_ts_module_block; directives : SubRange
    < Directive < B > >, SubRange < Directive >, directives =>
    ast_ts_module_block_get_directives, set_directives =>
    ast_ts_module_block_set_directives; body : SubRange < Stmt < B > >, SubRange < Stmt
    >, body => ast_ts_module_block_get_body, set_body => ast_ts_module_block_set_body;
}
wasm_node! {
    B, TsGlobalDeclaration, ts_global_declaration => ast_build_ts_global_declaration; id
    : IdentifierName < B >, IdentifierName, id => ast_ts_global_declaration_get_id,
    set_id => ast_ts_global_declaration_set_id; body : TsModuleBlock < B >,
    TsModuleBlock, body => ast_ts_global_declaration_get_body, set_body =>
    ast_ts_global_declaration_set_body; declare : bool, bool, declare =>
    ast_ts_global_declaration_get_declare, set_declare =>
    ast_ts_global_declaration_set_declare;
}
wasm_node! {
    B, TsParameterProperty, ts_parameter_property => ast_build_ts_parameter_property;
    decorators : SubRange < Decorator < B > >, SubRange < Decorator >, decorators =>
    ast_ts_parameter_property_get_decorators, set_decorators =>
    ast_ts_parameter_property_set_decorators; parameter : FormalParameter < B >,
    FormalParameter, parameter => ast_ts_parameter_property_get_parameter, set_parameter
    => ast_ts_parameter_property_set_parameter; r#override : bool, bool, r#override =>
    ast_ts_parameter_property_get_override, set_override =>
    ast_ts_parameter_property_set_override; readonly : bool, bool, readonly =>
    ast_ts_parameter_property_get_readonly, set_readonly =>
    ast_ts_parameter_property_set_readonly; accessibility : Accessibility, Accessibility,
    accessibility => ast_ts_parameter_property_get_accessibility, set_accessibility =>
    ast_ts_parameter_property_set_accessibility;
}
wasm_node! {
    B, TsThisParameter, ts_this_parameter => ast_build_ts_this_parameter; type_annotation
    : Option < TsTypeAnnotation < B > >, Option < TsTypeAnnotation >, type_annotation =>
    ast_ts_this_parameter_get_type_annotation, set_type_annotation =>
    ast_ts_this_parameter_set_type_annotation;
}
wasm_node! {
    B, TsAsExpression, ts_as_expression => ast_build_ts_as_expression; expression : Expr
    < B >, Expr, expression => ast_ts_as_expression_get_expression, set_expression =>
    ast_ts_as_expression_set_expression; type_annotation : TsType < B >, TsType,
    type_annotation => ast_ts_as_expression_get_type_annotation, set_type_annotation =>
    ast_ts_as_expression_set_type_annotation;
}
wasm_node! {
    B, TsSatisfiesExpression, ts_satisfies_expression =>
    ast_build_ts_satisfies_expression; expression : Expr < B >, Expr, expression =>
    ast_ts_satisfies_expression_get_expression, set_expression =>
    ast_ts_satisfies_expression_set_expression; type_annotation : TsType < B >, TsType,
    type_annotation => ast_ts_satisfies_expression_get_type_annotation,
    set_type_annotation => ast_ts_satisfies_expression_set_type_annotation;
}
wasm_node! {
    B, TsTypeAssertion, ts_type_assertion => ast_build_ts_type_assertion; type_annotation
    : TsType < B >, TsType, type_annotation => ast_ts_type_assertion_get_type_annotation,
    set_type_annotation => ast_ts_type_assertion_set_type_annotation; expression : Expr <
    B >, Expr, expression => ast_ts_type_assertion_get_expression, set_expression =>
    ast_ts_type_assertion_set_expression;
}
wasm_node! {
    B, TsNonNullExpression, ts_non_null_expression => ast_build_ts_non_null_expression;
    expression : Expr < B >, Expr, expression =>
    ast_ts_non_null_expression_get_expression, set_expression =>
    ast_ts_non_null_expression_set_expression;
}
wasm_node! {
    B, TsInstantiationExpression, ts_instantiation_expression =>
    ast_build_ts_instantiation_expression; expression : Expr < B >, Expr, expression =>
    ast_ts_instantiation_expression_get_expression, set_expression =>
    ast_ts_instantiation_expression_set_expression; type_arguments :
    TsTypeParameterInstantiation < B >, TsTypeParameterInstantiation, type_arguments =>
    ast_ts_instantiation_expression_get_type_arguments, set_type_arguments =>
    ast_ts_instantiation_expression_set_type_arguments;
}
wasm_node! {
    B, TsExportAssignment, ts_export_assignment => ast_build_ts_export_assignment;
    expression : Expr < B >, Expr, expression => ast_ts_export_assignment_get_expression,
    set_expression => ast_ts_export_assignment_set_expression;
}
wasm_node! {
    B, TsNamespaceExportDeclaration, ts_namespace_export_declaration =>
    ast_build_ts_namespace_export_declaration; id : IdentifierName < B >, IdentifierName,
    id => ast_ts_namespace_export_declaration_get_id, set_id =>
    ast_ts_namespace_export_declaration_set_id;
}
wasm_node! {
    B, TsImportEqualsDeclaration, ts_import_equals_declaration =>
    ast_build_ts_import_equals_declaration; id : BindingIdentifier < B >,
    BindingIdentifier, id => ast_ts_import_equals_declaration_get_id, set_id =>
    ast_ts_import_equals_declaration_set_id; module_reference : TsModuleReference < B >,
    TsModuleReference, module_reference =>
    ast_ts_import_equals_declaration_get_module_reference, set_module_reference =>
    ast_ts_import_equals_declaration_set_module_reference; import_kind :
    ImportOrExportKind, ImportOrExportKind, import_kind =>
    ast_ts_import_equals_declaration_get_import_kind, set_import_kind =>
    ast_ts_import_equals_declaration_set_import_kind;
}
wasm_node! {
    B, TsExternalModuleReference, ts_external_module_reference =>
    ast_build_ts_external_module_reference; expression : StringLiteral < B >,
    StringLiteral, expression => ast_ts_external_module_reference_get_expression,
    set_expression => ast_ts_external_module_reference_set_expression;
}
wasm_node! {
    B, TsIndexSignatureParameter, ts_index_signature_parameter =>
    ast_build_ts_index_signature_parameter; name : BindingIdentifier < B >,
    BindingIdentifier, name => ast_ts_index_signature_parameter_get_name, set_name =>
    ast_ts_index_signature_parameter_set_name; type_annotation : TsTypeAnnotation < B >,
    TsTypeAnnotation, type_annotation =>
    ast_ts_index_signature_parameter_get_type_annotation, set_type_annotation =>
    ast_ts_index_signature_parameter_set_type_annotation;
}
wasm_node! {
    B, JsxElement, jsx_element => ast_build_jsx_element; opening_element :
    JsxOpeningElement < B >, JsxOpeningElement, opening_element =>
    ast_jsx_element_get_opening_element, set_opening_element =>
    ast_jsx_element_set_opening_element; children : SubRange < JsxChild < B > >, SubRange
    < JsxChild >, children => ast_jsx_element_get_children, set_children =>
    ast_jsx_element_set_children; closing_element : Option < JsxClosingElement < B > >,
    Option < JsxClosingElement >, closing_element => ast_jsx_element_get_closing_element,
    set_closing_element => ast_jsx_element_set_closing_element;
}
wasm_node! {
    B, JsxOpeningElement, jsx_opening_element => ast_build_jsx_opening_element; name :
    JsxElementName < B >, JsxElementName, name => ast_jsx_opening_element_get_name,
    set_name => ast_jsx_opening_element_set_name; type_arguments : Option <
    TsTypeParameterInstantiation < B > >, Option < TsTypeParameterInstantiation >,
    type_arguments => ast_jsx_opening_element_get_type_arguments, set_type_arguments =>
    ast_jsx_opening_element_set_type_arguments; attributes : SubRange < JsxAttributeItem
    < B > >, SubRange < JsxAttributeItem >, attributes =>
    ast_jsx_opening_element_get_attributes, set_attributes =>
    ast_jsx_opening_element_set_attributes; self_closing : bool, bool, self_closing =>
    ast_jsx_opening_element_get_self_closing, set_self_closing =>
    ast_jsx_opening_element_set_self_closing;
}
wasm_node! {
    B, JsxClosingElement, jsx_closing_element => ast_build_jsx_closing_element; name :
    JsxElementName < B >, JsxElementName, name => ast_jsx_closing_element_get_name,
    set_name => ast_jsx_closing_element_set_name;
}
wasm_node! {
    B, JsxFragment, jsx_fragment => ast_build_jsx_fragment; opening_fragment :
    JsxOpeningFragment < B >, JsxOpeningFragment, opening_fragment =>
    ast_jsx_fragment_get_opening_fragment, set_opening_fragment =>
    ast_jsx_fragment_set_opening_fragment; children : SubRange < JsxChild < B > >,
    SubRange < JsxChild >, children => ast_jsx_fragment_get_children, set_children =>
    ast_jsx_fragment_set_children; closing_fragment : JsxClosingFragment < B >,
    JsxClosingFragment, closing_fragment => ast_jsx_fragment_get_closing_fragment,
    set_closing_fragment => ast_jsx_fragment_set_closing_fragment;
}
wasm_node! {
    B, JsxOpeningFragment, jsx_opening_fragment => ast_build_jsx_opening_fragment;
}
wasm_node! {
    B, JsxClosingFragment, jsx_closing_fragment => ast_build_jsx_closing_fragment;
}
wasm_node! {
    B, JsxIdentifier, jsx_identifier => ast_build_jsx_identifier; name : AstUtf8 < B >,
    AstUtf8, name => ast_jsx_identifier_get_name, set_name =>
    ast_jsx_identifier_set_name;
}
wasm_node! {
    B, JsxNamespacedName, jsx_namespaced_name => ast_build_jsx_namespaced_name; namespace
    : JsxIdentifier < B >, JsxIdentifier, namespace =>
    ast_jsx_namespaced_name_get_namespace, set_namespace =>
    ast_jsx_namespaced_name_set_namespace; name : JsxIdentifier < B >, JsxIdentifier,
    name => ast_jsx_namespaced_name_get_name, set_name =>
    ast_jsx_namespaced_name_set_name;
}
wasm_node! {
    B, JsxMemberExpression, jsx_member_expression => ast_build_jsx_member_expression;
    object : JsxMemberExpressionObject < B >, JsxMemberExpressionObject, object =>
    ast_jsx_member_expression_get_object, set_object =>
    ast_jsx_member_expression_set_object; property : JsxIdentifier < B >, JsxIdentifier,
    property => ast_jsx_member_expression_get_property, set_property =>
    ast_jsx_member_expression_set_property;
}
wasm_node! {
    B, JsxAttribute, jsx_attribute => ast_build_jsx_attribute; name : JsxAttributeName <
    B >, JsxAttributeName, name => ast_jsx_attribute_get_name, set_name =>
    ast_jsx_attribute_set_name; value : Option < JsxAttributeValue < B > >, Option <
    JsxAttributeValue >, value => ast_jsx_attribute_get_value, set_value =>
    ast_jsx_attribute_set_value;
}
wasm_node! {
    B, JsxSpreadAttribute, jsx_spread_attribute => ast_build_jsx_spread_attribute;
    argument : Expr < B >, Expr, argument => ast_jsx_spread_attribute_get_argument,
    set_argument => ast_jsx_spread_attribute_set_argument;
}
wasm_node! {
    B, JsxExpressionContainer, jsx_expression_container =>
    ast_build_jsx_expression_container; expression : JsxExpression < B >, JsxExpression,
    expression => ast_jsx_expression_container_get_expression, set_expression =>
    ast_jsx_expression_container_set_expression;
}
wasm_node! {
    B, JsxEmptyExpression, jsx_empty_expression => ast_build_jsx_empty_expression;
}
wasm_node! {
    B, JsxText, jsx_text => ast_build_jsx_text; value : AstUtf8 < B >, AstUtf8, value =>
    ast_jsx_text_get_value, set_value => ast_jsx_text_set_value;
}
wasm_node! {
    B, JsxSpreadChild, jsx_spread_child => ast_build_jsx_spread_child; expression : Expr
    < B >, Expr, expression => ast_jsx_spread_child_get_expression, set_expression =>
    ast_jsx_spread_child_set_expression;
}
