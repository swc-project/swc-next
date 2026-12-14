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
impl Wire for Program {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for Program {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for Program {
    const DEFAULT: Option<u32> = None;
}
impl Wire for Stmt {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for Stmt {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for Stmt {
    const DEFAULT: Option<u32> = None;
}
impl Wire for Decl {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for Decl {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for Decl {
    const DEFAULT: Option<u32> = None;
}
impl Wire for Expr {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for Expr {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for Expr {
    const DEFAULT: Option<u32> = None;
}
impl Wire for BindingPattern {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for BindingPattern {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for BindingPattern {
    const DEFAULT: Option<u32> = None;
}
impl Wire for AssignmentTarget {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for AssignmentTarget {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for AssignmentTarget {
    const DEFAULT: Option<u32> = None;
}
impl Wire for SimpleAssignmentTarget {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for SimpleAssignmentTarget {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for SimpleAssignmentTarget {
    const DEFAULT: Option<u32> = None;
}
impl Wire for PropertyKey {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for PropertyKey {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for PropertyKey {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ModuleExportName {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ModuleExportName {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ModuleExportName {
    const DEFAULT: Option<u32> = None;
}
impl Wire for Argument {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for Argument {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for Argument {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ObjectPropertyKind {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ObjectPropertyKind {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ObjectPropertyKind {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ForStatementInit {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ForStatementInit {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ForStatementInit {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ForStatementLeft {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ForStatementLeft {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ForStatementLeft {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ArrowFunctionBody {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ArrowFunctionBody {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ArrowFunctionBody {
    const DEFAULT: Option<u32> = None;
}
impl Wire for FormalParameterItem {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for FormalParameterItem {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for FormalParameterItem {
    const DEFAULT: Option<u32> = None;
}
impl Wire for FormalParameterPattern {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for FormalParameterPattern {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for FormalParameterPattern {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ClassElement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ClassElement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ClassElement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ImportDeclarationSpecifier {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ImportDeclarationSpecifier {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ImportDeclarationSpecifier {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ExportDefaultDeclarationKind {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ExportDefaultDeclarationKind {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ExportDefaultDeclarationKind {
    const DEFAULT: Option<u32> = None;
}
impl Wire for Super {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for Super {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for Super {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ThisExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ThisExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ThisExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for StringLiteral {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for StringLiteral {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for StringLiteral {
    const DEFAULT: Option<u32> = None;
}
impl Wire for NumericLiteral {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for NumericLiteral {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for NumericLiteral {
    const DEFAULT: Option<u32> = None;
}
impl Wire for BigIntLiteral {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for BigIntLiteral {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for BigIntLiteral {
    const DEFAULT: Option<u32> = None;
}
impl Wire for BooleanLiteral {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for BooleanLiteral {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for BooleanLiteral {
    const DEFAULT: Option<u32> = None;
}
impl Wire for NullLiteral {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for NullLiteral {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for NullLiteral {
    const DEFAULT: Option<u32> = None;
}
impl Wire for RegExpLiteral {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for RegExpLiteral {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for RegExpLiteral {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TemplateLiteral {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TemplateLiteral {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TemplateLiteral {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TemplateElement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TemplateElement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TemplateElement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for IdentifierReference {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for IdentifierReference {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for IdentifierReference {
    const DEFAULT: Option<u32> = None;
}
impl Wire for PrivateIdentifier {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for PrivateIdentifier {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for PrivateIdentifier {
    const DEFAULT: Option<u32> = None;
}
impl Wire for BindingIdentifier {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for BindingIdentifier {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for BindingIdentifier {
    const DEFAULT: Option<u32> = None;
}
impl Wire for IdentifierName {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for IdentifierName {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for IdentifierName {
    const DEFAULT: Option<u32> = None;
}
impl Wire for LabelIdentifier {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for LabelIdentifier {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for LabelIdentifier {
    const DEFAULT: Option<u32> = None;
}
impl Wire for AssignmentPattern {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for AssignmentPattern {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for AssignmentPattern {
    const DEFAULT: Option<u32> = None;
}
impl Wire for BindingRestElement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for BindingRestElement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for BindingRestElement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ArrayPattern {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ArrayPattern {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ArrayPattern {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ObjectPattern {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ObjectPattern {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ObjectPattern {
    const DEFAULT: Option<u32> = None;
}
impl Wire for BindingProperty {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for BindingProperty {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for BindingProperty {
    const DEFAULT: Option<u32> = None;
}
impl Wire for BinaryExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for BinaryExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for BinaryExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for LogicalExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for LogicalExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for LogicalExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ConditionalExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ConditionalExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ConditionalExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for UnaryExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for UnaryExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for UnaryExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for UpdateExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for UpdateExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for UpdateExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for AssignmentExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for AssignmentExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for AssignmentExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for VariableDeclaration {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for VariableDeclaration {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for VariableDeclaration {
    const DEFAULT: Option<u32> = None;
}
impl Wire for VariableDeclarator {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for VariableDeclarator {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for VariableDeclarator {
    const DEFAULT: Option<u32> = None;
}
impl Wire for IfStatement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for IfStatement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for IfStatement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for SwitchStatement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for SwitchStatement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for SwitchStatement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for SwitchCase {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for SwitchCase {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for SwitchCase {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ForStatement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ForStatement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ForStatement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ForInStatement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ForInStatement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ForInStatement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ForOfStatement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ForOfStatement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ForOfStatement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TryStatement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TryStatement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TryStatement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for CatchClause {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for CatchClause {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for CatchClause {
    const DEFAULT: Option<u32> = None;
}
impl Wire for BreakStatement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for BreakStatement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for BreakStatement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ContinueStatement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ContinueStatement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ContinueStatement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for LabeledStatement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for LabeledStatement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for LabeledStatement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ExpressionStatement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ExpressionStatement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ExpressionStatement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ReturnStatement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ReturnStatement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ReturnStatement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ThrowStatement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ThrowStatement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ThrowStatement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for DebuggerStatement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for DebuggerStatement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for DebuggerStatement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for EmptyStatement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for EmptyStatement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for EmptyStatement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for Directive {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for Directive {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for Directive {
    const DEFAULT: Option<u32> = None;
}
impl Wire for Decorator {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for Decorator {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for Decorator {
    const DEFAULT: Option<u32> = None;
}
impl Wire for Class {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for Class {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for Class {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ClassBody {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ClassBody {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ClassBody {
    const DEFAULT: Option<u32> = None;
}
impl Wire for MethodDefinition {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for MethodDefinition {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for MethodDefinition {
    const DEFAULT: Option<u32> = None;
}
impl Wire for PropertyDefinition {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for PropertyDefinition {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for PropertyDefinition {
    const DEFAULT: Option<u32> = None;
}
impl Wire for StaticBlock {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for StaticBlock {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for StaticBlock {
    const DEFAULT: Option<u32> = None;
}
impl Wire for Function {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for Function {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for Function {
    const DEFAULT: Option<u32> = None;
}
impl Wire for FunctionBody {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for FunctionBody {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for FunctionBody {
    const DEFAULT: Option<u32> = None;
}
impl Wire for BlockStatement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for BlockStatement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for BlockStatement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for WhileStatement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for WhileStatement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for WhileStatement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for DoWhileStatement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for DoWhileStatement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for DoWhileStatement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for WithStatement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for WithStatement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for WithStatement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for FormalParameters {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for FormalParameters {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for FormalParameters {
    const DEFAULT: Option<u32> = None;
}
impl Wire for FormalParameter {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for FormalParameter {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for FormalParameter {
    const DEFAULT: Option<u32> = None;
}
impl Wire for FormalParameterRest {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for FormalParameterRest {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for FormalParameterRest {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ArrayExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ArrayExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ArrayExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ObjectExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ObjectExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ObjectExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for SpreadElement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for SpreadElement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for SpreadElement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ObjectProperty {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ObjectProperty {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ObjectProperty {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ParenthesizedExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ParenthesizedExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ParenthesizedExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ArrowFunctionExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ArrowFunctionExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ArrowFunctionExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for SequenceExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for SequenceExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for SequenceExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for MemberExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for MemberExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for MemberExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for CallExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for CallExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for CallExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ChainExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ChainExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ChainExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TaggedTemplateExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TaggedTemplateExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TaggedTemplateExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for NewExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for NewExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for NewExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for AwaitExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for AwaitExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for AwaitExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for YieldExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for YieldExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for YieldExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for MetaProperty {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for MetaProperty {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for MetaProperty {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ImportExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ImportExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ImportExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ImportDeclaration {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ImportDeclaration {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ImportDeclaration {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ImportSpecifier {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ImportSpecifier {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ImportSpecifier {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ImportDefaultSpecifier {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ImportDefaultSpecifier {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ImportDefaultSpecifier {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ImportNamespaceSpecifier {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ImportNamespaceSpecifier {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ImportNamespaceSpecifier {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ImportAttribute {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ImportAttribute {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ImportAttribute {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ExportNamedDeclaration {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ExportNamedDeclaration {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ExportNamedDeclaration {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ExportDefaultDeclaration {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ExportDefaultDeclaration {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ExportDefaultDeclaration {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ExportAllDeclaration {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ExportAllDeclaration {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ExportAllDeclaration {
    const DEFAULT: Option<u32> = None;
}
impl Wire for ExportSpecifier {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for ExportSpecifier {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for ExportSpecifier {
    const DEFAULT: Option<u32> = None;
}
impl Wire for Hashbang {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for Hashbang {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for Hashbang {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsType {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsType {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsType {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsTypeName {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsTypeName {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsTypeName {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsQualifiedNameLeft {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsQualifiedNameLeft {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsQualifiedNameLeft {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsImportTypeQualifier {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsImportTypeQualifier {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsImportTypeQualifier {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsTypeQueryExprName {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsTypeQueryExprName {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsTypeQueryExprName {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsLiteral {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsLiteral {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsLiteral {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsTupleElement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsTupleElement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsTupleElement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsTypeElement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsTypeElement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsTypeElement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsTypePredicateName {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsTypePredicateName {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsTypePredicateName {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsEnumMemberName {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsEnumMemberName {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsEnumMemberName {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsModuleName {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsModuleName {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsModuleName {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsModuleBody {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsModuleBody {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsModuleBody {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsModuleReference {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsModuleReference {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsModuleReference {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsFunction {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsFunction {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsFunction {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsMethodDefinition {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsMethodDefinition {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsMethodDefinition {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsTypeAnnotation {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsTypeAnnotation {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsTypeAnnotation {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsAnyKeyword {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsAnyKeyword {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsAnyKeyword {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsUnknownKeyword {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsUnknownKeyword {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsUnknownKeyword {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsNeverKeyword {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsNeverKeyword {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsNeverKeyword {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsVoidKeyword {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsVoidKeyword {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsVoidKeyword {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsNullKeyword {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsNullKeyword {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsNullKeyword {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsUndefinedKeyword {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsUndefinedKeyword {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsUndefinedKeyword {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsStringKeyword {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsStringKeyword {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsStringKeyword {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsNumberKeyword {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsNumberKeyword {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsNumberKeyword {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsBigIntKeyword {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsBigIntKeyword {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsBigIntKeyword {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsBooleanKeyword {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsBooleanKeyword {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsBooleanKeyword {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsSymbolKeyword {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsSymbolKeyword {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsSymbolKeyword {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsObjectKeyword {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsObjectKeyword {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsObjectKeyword {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsIntrinsicKeyword {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsIntrinsicKeyword {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsIntrinsicKeyword {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsThisType {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsThisType {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsThisType {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsTypeReference {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsTypeReference {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsTypeReference {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsQualifiedName {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsQualifiedName {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsQualifiedName {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsTypeQuery {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsTypeQuery {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsTypeQuery {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsImportType {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsImportType {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsImportType {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsTypeParameter {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsTypeParameter {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsTypeParameter {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsTypeParameterDeclaration {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsTypeParameterDeclaration {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsTypeParameterDeclaration {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsTypeParameterInstantiation {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsTypeParameterInstantiation {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsTypeParameterInstantiation {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsLiteralType {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsLiteralType {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsLiteralType {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsTemplateLiteralType {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsTemplateLiteralType {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsTemplateLiteralType {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsArrayType {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsArrayType {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsArrayType {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsIndexedAccessType {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsIndexedAccessType {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsIndexedAccessType {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsTupleType {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsTupleType {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsTupleType {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsNamedTupleMember {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsNamedTupleMember {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsNamedTupleMember {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsOptionalType {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsOptionalType {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsOptionalType {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsRestType {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsRestType {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsRestType {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsJsDocNullableType {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsJsDocNullableType {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsJsDocNullableType {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsJsDocNonNullableType {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsJsDocNonNullableType {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsJsDocNonNullableType {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsJsDocUnknownType {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsJsDocUnknownType {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsJsDocUnknownType {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsUnionType {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsUnionType {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsUnionType {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsIntersectionType {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsIntersectionType {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsIntersectionType {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsConditionalType {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsConditionalType {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsConditionalType {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsInferType {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsInferType {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsInferType {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsTypeOperator {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsTypeOperator {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsTypeOperator {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsParenthesizedType {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsParenthesizedType {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsParenthesizedType {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsFunctionType {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsFunctionType {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsFunctionType {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsConstructorType {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsConstructorType {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsConstructorType {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsTypePredicate {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsTypePredicate {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsTypePredicate {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsTypeLiteral {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsTypeLiteral {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsTypeLiteral {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsMappedType {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsMappedType {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsMappedType {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsPropertySignature {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsPropertySignature {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsPropertySignature {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsMethodSignature {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsMethodSignature {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsMethodSignature {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsCallSignatureDeclaration {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsCallSignatureDeclaration {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsCallSignatureDeclaration {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsConstructSignatureDeclaration {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsConstructSignatureDeclaration {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsConstructSignatureDeclaration {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsIndexSignature {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsIndexSignature {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsIndexSignature {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsTypeAliasDeclaration {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsTypeAliasDeclaration {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsTypeAliasDeclaration {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsInterfaceDeclaration {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsInterfaceDeclaration {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsInterfaceDeclaration {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsInterfaceBody {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsInterfaceBody {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsInterfaceBody {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsInterfaceHeritage {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsInterfaceHeritage {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsInterfaceHeritage {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsClassImplements {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsClassImplements {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsClassImplements {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsEnumDeclaration {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsEnumDeclaration {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsEnumDeclaration {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsEnumBody {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsEnumBody {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsEnumBody {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsEnumMember {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsEnumMember {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsEnumMember {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsModuleDeclaration {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsModuleDeclaration {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsModuleDeclaration {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsModuleBlock {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsModuleBlock {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsModuleBlock {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsGlobalDeclaration {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsGlobalDeclaration {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsGlobalDeclaration {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsParameterProperty {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsParameterProperty {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsParameterProperty {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsThisParameter {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsThisParameter {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsThisParameter {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsAsExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsAsExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsAsExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsSatisfiesExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsSatisfiesExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsSatisfiesExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsTypeAssertion {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsTypeAssertion {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsTypeAssertion {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsNonNullExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsNonNullExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsNonNullExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsInstantiationExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsInstantiationExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsInstantiationExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsExportAssignment {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsExportAssignment {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsExportAssignment {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsNamespaceExportDeclaration {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsNamespaceExportDeclaration {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsNamespaceExportDeclaration {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsImportEqualsDeclaration {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsImportEqualsDeclaration {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsImportEqualsDeclaration {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsExternalModuleReference {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsExternalModuleReference {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsExternalModuleReference {
    const DEFAULT: Option<u32> = None;
}
impl Wire for TsIndexSignatureParameter {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for TsIndexSignatureParameter {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for TsIndexSignatureParameter {
    const DEFAULT: Option<u32> = None;
}
impl Wire for JsxElementName {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for JsxElementName {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for JsxElementName {
    const DEFAULT: Option<u32> = None;
}
impl Wire for JsxMemberExpressionObject {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for JsxMemberExpressionObject {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for JsxMemberExpressionObject {
    const DEFAULT: Option<u32> = None;
}
impl Wire for JsxAttributeName {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for JsxAttributeName {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for JsxAttributeName {
    const DEFAULT: Option<u32> = None;
}
impl Wire for JsxAttributeItem {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for JsxAttributeItem {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for JsxAttributeItem {
    const DEFAULT: Option<u32> = None;
}
impl Wire for JsxAttributeValue {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for JsxAttributeValue {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for JsxAttributeValue {
    const DEFAULT: Option<u32> = None;
}
impl Wire for JsxExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for JsxExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for JsxExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for JsxChild {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for JsxChild {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for JsxChild {
    const DEFAULT: Option<u32> = None;
}
impl Wire for JsxElement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for JsxElement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for JsxElement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for JsxOpeningElement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for JsxOpeningElement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for JsxOpeningElement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for JsxClosingElement {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for JsxClosingElement {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for JsxClosingElement {
    const DEFAULT: Option<u32> = None;
}
impl Wire for JsxFragment {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for JsxFragment {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for JsxFragment {
    const DEFAULT: Option<u32> = None;
}
impl Wire for JsxOpeningFragment {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for JsxOpeningFragment {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for JsxOpeningFragment {
    const DEFAULT: Option<u32> = None;
}
impl Wire for JsxClosingFragment {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for JsxClosingFragment {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for JsxClosingFragment {
    const DEFAULT: Option<u32> = None;
}
impl Wire for JsxIdentifier {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for JsxIdentifier {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for JsxIdentifier {
    const DEFAULT: Option<u32> = None;
}
impl Wire for JsxNamespacedName {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for JsxNamespacedName {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for JsxNamespacedName {
    const DEFAULT: Option<u32> = None;
}
impl Wire for JsxMemberExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for JsxMemberExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for JsxMemberExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for JsxAttribute {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for JsxAttribute {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for JsxAttribute {
    const DEFAULT: Option<u32> = None;
}
impl Wire for JsxSpreadAttribute {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for JsxSpreadAttribute {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for JsxSpreadAttribute {
    const DEFAULT: Option<u32> = None;
}
impl Wire for JsxExpressionContainer {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for JsxExpressionContainer {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for JsxExpressionContainer {
    const DEFAULT: Option<u32> = None;
}
impl Wire for JsxEmptyExpression {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for JsxEmptyExpression {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for JsxEmptyExpression {
    const DEFAULT: Option<u32> = None;
}
impl Wire for JsxText {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for JsxText {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for JsxText {
    const DEFAULT: Option<u32> = None;
}
impl Wire for JsxSpreadChild {
    type Raw = u32;
    fn encode(self) -> u32 {
        self.node_id().raw()
    }
    fn decode(raw: u32) -> Self {
        unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
    }
}
impl OptionalWire for JsxSpreadChild {
    const NONE: u32 = u32::MAX;
}
impl WireDefault for JsxSpreadChild {
    const DEFAULT: Option<u32> = None;
}
impl Wire for SubRange<Directive> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<Directive> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<Stmt> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<Stmt> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<TemplateElement> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<TemplateElement> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<Expr> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<Expr> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<Option<BindingPattern>> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<Option<BindingPattern>> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<BindingProperty> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<BindingProperty> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<VariableDeclarator> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<VariableDeclarator> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<SwitchCase> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<SwitchCase> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<Decorator> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<Decorator> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<TsClassImplements> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<TsClassImplements> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<ClassElement> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<ClassElement> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<FormalParameterItem> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<FormalParameterItem> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<Option<Argument>> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<Option<Argument>> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<ObjectPropertyKind> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<ObjectPropertyKind> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<Argument> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<Argument> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<ImportDeclarationSpecifier> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<ImportDeclarationSpecifier> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<ImportAttribute> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<ImportAttribute> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<ExportSpecifier> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<ExportSpecifier> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<TsTypeParameter> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<TsTypeParameter> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<TsType> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<TsType> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<TsTupleElement> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<TsTupleElement> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<TsTypeElement> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<TsTypeElement> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<TsIndexSignatureParameter> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<TsIndexSignatureParameter> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<TsInterfaceHeritage> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<TsInterfaceHeritage> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<TsEnumMember> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<TsEnumMember> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<JsxChild> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<JsxChild> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for SubRange<JsxAttributeItem> {
    type Raw = u64;
    fn encode(self) -> u64 {
        let (start, end) = storage::sub_range_bounds(self);
        pack(start.raw(), end.raw())
    }
    fn decode(raw: u64) -> Self {
        let (start, end) = crate::wire::unpack(raw);
        unsafe {
            storage::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}
impl WireDefault for SubRange<JsxAttributeItem> {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for AstUtf8 {
    type Raw = u64;
    fn encode(self) -> u64 {
        storage::utf8_to_raw(self)
    }
    fn decode(raw: u64) -> Self {
        unsafe { storage::utf8_from_raw(raw) }
    }
}
impl OptionalWire for AstUtf8 {
    const NONE: u64 = u64::MAX;
}
impl WireDefault for AstUtf8 {
    const DEFAULT: Option<u64> = Some(0);
}
impl Wire for AstWtf8 {
    type Raw = u64;
    fn encode(self) -> u64 {
        storage::wtf8_to_raw(self)
    }
    fn decode(raw: u64) -> Self {
        unsafe { storage::wtf8_from_raw(raw) }
    }
}
impl WireDefault for AstWtf8 {
    const DEFAULT: Option<u64> = Some(0);
}
wasm_node! {
    Program, program => ast_build_program; directives : SubRange < Directive >,
    directives => ast_program_get_directives, set_directives =>
    ast_program_set_directives; body : SubRange < Stmt >, body => ast_program_get_body,
    set_body => ast_program_set_body; hashbang : Option < Hashbang >, hashbang =>
    ast_program_get_hashbang, set_hashbang => ast_program_set_hashbang;
}
wasm_node! {
    Super, super_ => ast_build_super;
}
wasm_node! {
    ThisExpression, this_expression => ast_build_this_expression;
}
wasm_node! {
    StringLiteral, string_literal => ast_build_string_literal; value : AstWtf8, value =>
    ast_string_literal_get_value, set_value => ast_string_literal_set_value; raw :
    AstUtf8, raw => ast_string_literal_get_raw, set_raw => ast_string_literal_set_raw;
}
wasm_node! {
    NumericLiteral, numeric_literal => ast_build_numeric_literal; value : f64, value =>
    ast_numeric_literal_get_value, set_value => ast_numeric_literal_set_value; raw :
    Option < AstUtf8 >, raw => ast_numeric_literal_get_raw, set_raw =>
    ast_numeric_literal_set_raw;
}
wasm_node! {
    BigIntLiteral, big_int_literal => ast_build_big_int_literal; raw : AstUtf8, raw =>
    ast_big_int_literal_get_raw, set_raw => ast_big_int_literal_set_raw;
}
wasm_node! {
    BooleanLiteral, boolean_literal => ast_build_boolean_literal; value : bool, value =>
    ast_boolean_literal_get_value, set_value => ast_boolean_literal_set_value;
}
wasm_node! {
    NullLiteral, null_literal => ast_build_null_literal;
}
wasm_node! {
    RegExpLiteral, reg_exp_literal => ast_build_reg_exp_literal; pattern : AstUtf8,
    pattern => ast_reg_exp_literal_get_pattern, set_pattern =>
    ast_reg_exp_literal_set_pattern; flags : AstUtf8, flags =>
    ast_reg_exp_literal_get_flags, set_flags => ast_reg_exp_literal_set_flags;
}
wasm_node! {
    TemplateLiteral, template_literal => ast_build_template_literal; quasis : SubRange <
    TemplateElement >, quasis => ast_template_literal_get_quasis, set_quasis =>
    ast_template_literal_set_quasis; expressions : SubRange < Expr >, expressions =>
    ast_template_literal_get_expressions, set_expressions =>
    ast_template_literal_set_expressions;
}
wasm_node! {
    TemplateElement, template_element => ast_build_template_element; cooked : AstWtf8,
    cooked => ast_template_element_get_cooked, set_cooked =>
    ast_template_element_set_cooked; raw : AstUtf8, raw => ast_template_element_get_raw,
    set_raw => ast_template_element_set_raw; tail : bool, tail =>
    ast_template_element_get_tail, set_tail => ast_template_element_set_tail;
    is_cooked_undefined : bool, is_cooked_undefined =>
    ast_template_element_get_is_cooked_undefined, set_is_cooked_undefined =>
    ast_template_element_set_is_cooked_undefined;
}
wasm_node! {
    IdentifierReference, identifier_reference => ast_build_identifier_reference; name :
    AstUtf8, name => ast_identifier_reference_get_name, set_name =>
    ast_identifier_reference_set_name;
}
wasm_node! {
    PrivateIdentifier, private_identifier => ast_build_private_identifier; name :
    AstUtf8, name => ast_private_identifier_get_name, set_name =>
    ast_private_identifier_set_name;
}
wasm_node! {
    BindingIdentifier, binding_identifier => ast_build_binding_identifier; name :
    AstUtf8, name => ast_binding_identifier_get_name, set_name =>
    ast_binding_identifier_set_name;
}
wasm_node! {
    IdentifierName, identifier_name => ast_build_identifier_name; name : AstUtf8, name =>
    ast_identifier_name_get_name, set_name => ast_identifier_name_set_name;
}
wasm_node! {
    LabelIdentifier, label_identifier => ast_build_label_identifier; name : AstUtf8, name
    => ast_label_identifier_get_name, set_name => ast_label_identifier_set_name;
}
wasm_node! {
    AssignmentPattern, assignment_pattern => ast_build_assignment_pattern; left :
    BindingPattern, left => ast_assignment_pattern_get_left, set_left =>
    ast_assignment_pattern_set_left; right : Expr, right =>
    ast_assignment_pattern_get_right, set_right => ast_assignment_pattern_set_right;
}
wasm_node! {
    BindingRestElement, binding_rest_element => ast_build_binding_rest_element; argument
    : BindingPattern, argument => ast_binding_rest_element_get_argument, set_argument =>
    ast_binding_rest_element_set_argument;
}
wasm_node! {
    ArrayPattern, array_pattern => ast_build_array_pattern; elements : SubRange < Option
    < BindingPattern > >, elements => ast_array_pattern_get_elements, set_elements =>
    ast_array_pattern_set_elements; rest : Option < BindingRestElement >, rest =>
    ast_array_pattern_get_rest, set_rest => ast_array_pattern_set_rest;
}
wasm_node! {
    ObjectPattern, object_pattern => ast_build_object_pattern; properties : SubRange <
    BindingProperty >, properties => ast_object_pattern_get_properties, set_properties =>
    ast_object_pattern_set_properties; rest : Option < BindingRestElement >, rest =>
    ast_object_pattern_get_rest, set_rest => ast_object_pattern_set_rest;
}
wasm_node! {
    BindingProperty, binding_property => ast_build_binding_property; key : PropertyKey,
    key => ast_binding_property_get_key, set_key => ast_binding_property_set_key; value :
    BindingPattern, value => ast_binding_property_get_value, set_value =>
    ast_binding_property_set_value; shorthand : bool, shorthand =>
    ast_binding_property_get_shorthand, set_shorthand =>
    ast_binding_property_set_shorthand; computed : bool, computed =>
    ast_binding_property_get_computed, set_computed => ast_binding_property_set_computed;
}
wasm_node! {
    BinaryExpression, binary_expression => ast_build_binary_expression; left : Expr, left
    => ast_binary_expression_get_left, set_left => ast_binary_expression_set_left; right
    : Expr, right => ast_binary_expression_get_right, set_right =>
    ast_binary_expression_set_right; operator : BinaryOperator, operator =>
    ast_binary_expression_get_operator, set_operator =>
    ast_binary_expression_set_operator;
}
wasm_node! {
    LogicalExpression, logical_expression => ast_build_logical_expression; left : Expr,
    left => ast_logical_expression_get_left, set_left => ast_logical_expression_set_left;
    right : Expr, right => ast_logical_expression_get_right, set_right =>
    ast_logical_expression_set_right; operator : LogicalOperator, operator =>
    ast_logical_expression_get_operator, set_operator =>
    ast_logical_expression_set_operator;
}
wasm_node! {
    ConditionalExpression, conditional_expression => ast_build_conditional_expression;
    test : Expr, test => ast_conditional_expression_get_test, set_test =>
    ast_conditional_expression_set_test; consequent : Expr, consequent =>
    ast_conditional_expression_get_consequent, set_consequent =>
    ast_conditional_expression_set_consequent; alternate : Expr, alternate =>
    ast_conditional_expression_get_alternate, set_alternate =>
    ast_conditional_expression_set_alternate;
}
wasm_node! {
    UnaryExpression, unary_expression => ast_build_unary_expression; argument : Expr,
    argument => ast_unary_expression_get_argument, set_argument =>
    ast_unary_expression_set_argument; operator : UnaryOperator, operator =>
    ast_unary_expression_get_operator, set_operator => ast_unary_expression_set_operator;
}
wasm_node! {
    UpdateExpression, update_expression => ast_build_update_expression; argument :
    SimpleAssignmentTarget, argument => ast_update_expression_get_argument, set_argument
    => ast_update_expression_set_argument; operator : UpdateOperator, operator =>
    ast_update_expression_get_operator, set_operator =>
    ast_update_expression_set_operator; prefix : bool, prefix =>
    ast_update_expression_get_prefix, set_prefix => ast_update_expression_set_prefix;
}
wasm_node! {
    AssignmentExpression, assignment_expression => ast_build_assignment_expression; left
    : AssignmentTarget, left => ast_assignment_expression_get_left, set_left =>
    ast_assignment_expression_set_left; right : Expr, right =>
    ast_assignment_expression_get_right, set_right =>
    ast_assignment_expression_set_right; operator : AssignmentOperator, operator =>
    ast_assignment_expression_get_operator, set_operator =>
    ast_assignment_expression_set_operator;
}
wasm_node! {
    VariableDeclaration, variable_declaration => ast_build_variable_declaration; kind :
    VariableKind, kind => ast_variable_declaration_get_kind, set_kind =>
    ast_variable_declaration_set_kind; declarators : SubRange < VariableDeclarator >,
    declarators => ast_variable_declaration_get_declarators, set_declarators =>
    ast_variable_declaration_set_declarators; declare : bool, declare =>
    ast_variable_declaration_get_declare, set_declare =>
    ast_variable_declaration_set_declare;
}
wasm_node! {
    VariableDeclarator, variable_declarator => ast_build_variable_declarator; id :
    BindingPattern, id => ast_variable_declarator_get_id, set_id =>
    ast_variable_declarator_set_id; type_annotation : Option < TsTypeAnnotation >,
    type_annotation => ast_variable_declarator_get_type_annotation, set_type_annotation
    => ast_variable_declarator_set_type_annotation; init : Option < Expr >, init =>
    ast_variable_declarator_get_init, set_init => ast_variable_declarator_set_init;
    definite : bool, definite => ast_variable_declarator_get_definite, set_definite =>
    ast_variable_declarator_set_definite;
}
wasm_node! {
    IfStatement, if_statement => ast_build_if_statement; test : Expr, test =>
    ast_if_statement_get_test, set_test => ast_if_statement_set_test; consequent : Stmt,
    consequent => ast_if_statement_get_consequent, set_consequent =>
    ast_if_statement_set_consequent; alternate : Option < Stmt >, alternate =>
    ast_if_statement_get_alternate, set_alternate => ast_if_statement_set_alternate;
}
wasm_node! {
    SwitchStatement, switch_statement => ast_build_switch_statement; discriminant : Expr,
    discriminant => ast_switch_statement_get_discriminant, set_discriminant =>
    ast_switch_statement_set_discriminant; cases : SubRange < SwitchCase >, cases =>
    ast_switch_statement_get_cases, set_cases => ast_switch_statement_set_cases;
}
wasm_node! {
    SwitchCase, switch_case => ast_build_switch_case; test : Option < Expr >, test =>
    ast_switch_case_get_test, set_test => ast_switch_case_set_test; consequent : SubRange
    < Stmt >, consequent => ast_switch_case_get_consequent, set_consequent =>
    ast_switch_case_set_consequent;
}
wasm_node! {
    ForStatement, for_statement => ast_build_for_statement; init : Option <
    ForStatementInit >, init => ast_for_statement_get_init, set_init =>
    ast_for_statement_set_init; test : Option < Expr >, test =>
    ast_for_statement_get_test, set_test => ast_for_statement_set_test; update : Option <
    Expr >, update => ast_for_statement_get_update, set_update =>
    ast_for_statement_set_update; body : Stmt, body => ast_for_statement_get_body,
    set_body => ast_for_statement_set_body;
}
wasm_node! {
    ForInStatement, for_in_statement => ast_build_for_in_statement; left :
    ForStatementLeft, left => ast_for_in_statement_get_left, set_left =>
    ast_for_in_statement_set_left; right : Expr, right => ast_for_in_statement_get_right,
    set_right => ast_for_in_statement_set_right; body : Stmt, body =>
    ast_for_in_statement_get_body, set_body => ast_for_in_statement_set_body;
}
wasm_node! {
    ForOfStatement, for_of_statement => ast_build_for_of_statement; left :
    ForStatementLeft, left => ast_for_of_statement_get_left, set_left =>
    ast_for_of_statement_set_left; right : Expr, right => ast_for_of_statement_get_right,
    set_right => ast_for_of_statement_set_right; body : Stmt, body =>
    ast_for_of_statement_get_body, set_body => ast_for_of_statement_set_body; r#await :
    bool, r#await => ast_for_of_statement_get_await, set_await =>
    ast_for_of_statement_set_await;
}
wasm_node! {
    TryStatement, try_statement => ast_build_try_statement; block : BlockStatement, block
    => ast_try_statement_get_block, set_block => ast_try_statement_set_block; handler :
    Option < CatchClause >, handler => ast_try_statement_get_handler, set_handler =>
    ast_try_statement_set_handler; finalizer : Option < BlockStatement >, finalizer =>
    ast_try_statement_get_finalizer, set_finalizer => ast_try_statement_set_finalizer;
}
wasm_node! {
    CatchClause, catch_clause => ast_build_catch_clause; param : Option < BindingPattern
    >, param => ast_catch_clause_get_param, set_param => ast_catch_clause_set_param;
    type_annotation : Option < TsTypeAnnotation >, type_annotation =>
    ast_catch_clause_get_type_annotation, set_type_annotation =>
    ast_catch_clause_set_type_annotation; body : BlockStatement, body =>
    ast_catch_clause_get_body, set_body => ast_catch_clause_set_body;
}
wasm_node! {
    BreakStatement, break_statement => ast_build_break_statement; label : Option <
    LabelIdentifier >, label => ast_break_statement_get_label, set_label =>
    ast_break_statement_set_label;
}
wasm_node! {
    ContinueStatement, continue_statement => ast_build_continue_statement; label : Option
    < LabelIdentifier >, label => ast_continue_statement_get_label, set_label =>
    ast_continue_statement_set_label;
}
wasm_node! {
    LabeledStatement, labeled_statement => ast_build_labeled_statement; label :
    LabelIdentifier, label => ast_labeled_statement_get_label, set_label =>
    ast_labeled_statement_set_label; body : Stmt, body => ast_labeled_statement_get_body,
    set_body => ast_labeled_statement_set_body;
}
wasm_node! {
    ExpressionStatement, expression_statement => ast_build_expression_statement;
    expression : Expr, expression => ast_expression_statement_get_expression,
    set_expression => ast_expression_statement_set_expression;
}
wasm_node! {
    ReturnStatement, return_statement => ast_build_return_statement; argument : Option <
    Expr >, argument => ast_return_statement_get_argument, set_argument =>
    ast_return_statement_set_argument;
}
wasm_node! {
    ThrowStatement, throw_statement => ast_build_throw_statement; argument : Expr,
    argument => ast_throw_statement_get_argument, set_argument =>
    ast_throw_statement_set_argument;
}
wasm_node! {
    DebuggerStatement, debugger_statement => ast_build_debugger_statement;
}
wasm_node! {
    EmptyStatement, empty_statement => ast_build_empty_statement;
}
wasm_node! {
    Directive, directive => ast_build_directive; expression : StringLiteral, expression
    => ast_directive_get_expression, set_expression => ast_directive_set_expression;
    value : AstUtf8, value => ast_directive_get_value, set_value =>
    ast_directive_set_value;
}
wasm_node! {
    Decorator, decorator => ast_build_decorator; expression : Expr, expression =>
    ast_decorator_get_expression, set_expression => ast_decorator_set_expression;
}
wasm_node! {
    Class, class => ast_build_class; class_type : ClassType, class_type =>
    ast_class_get_class_type, set_class_type => ast_class_set_class_type; decorators :
    SubRange < Decorator >, decorators => ast_class_get_decorators, set_decorators =>
    ast_class_set_decorators; id : Option < BindingIdentifier >, id => ast_class_get_id,
    set_id => ast_class_set_id; type_parameters : Option < TsTypeParameterDeclaration >,
    type_parameters => ast_class_get_type_parameters, set_type_parameters =>
    ast_class_set_type_parameters; super_class : Option < Expr >, super_class =>
    ast_class_get_super_class, set_super_class => ast_class_set_super_class;
    super_type_arguments : Option < TsTypeParameterInstantiation >, super_type_arguments
    => ast_class_get_super_type_arguments, set_super_type_arguments =>
    ast_class_set_super_type_arguments; implements : SubRange < TsClassImplements >,
    implements => ast_class_get_implements, set_implements => ast_class_set_implements;
    body : ClassBody, body => ast_class_get_body, set_body => ast_class_set_body;
    r#abstract : bool, r#abstract => ast_class_get_abstract, set_abstract =>
    ast_class_set_abstract; declare : bool, declare => ast_class_get_declare, set_declare
    => ast_class_set_declare;
}
wasm_node! {
    ClassBody, class_body => ast_build_class_body; body : SubRange < ClassElement >, body
    => ast_class_body_get_body, set_body => ast_class_body_set_body;
}
wasm_node! {
    MethodDefinition, method_definition => ast_build_method_definition; decorators :
    SubRange < Decorator >, decorators => ast_method_definition_get_decorators,
    set_decorators => ast_method_definition_set_decorators; key : PropertyKey, key =>
    ast_method_definition_get_key, set_key => ast_method_definition_set_key; value :
    Function, value => ast_method_definition_get_value, set_value =>
    ast_method_definition_set_value; kind : MethodDefinitionKind, kind =>
    ast_method_definition_get_kind, set_kind => ast_method_definition_set_kind; computed
    : bool, computed => ast_method_definition_get_computed, set_computed =>
    ast_method_definition_set_computed; r#static : bool, r#static =>
    ast_method_definition_get_static, set_static => ast_method_definition_set_static;
    r#override : bool, r#override => ast_method_definition_get_override, set_override =>
    ast_method_definition_set_override; optional : bool, optional =>
    ast_method_definition_get_optional, set_optional =>
    ast_method_definition_set_optional; r#abstract : bool, r#abstract =>
    ast_method_definition_get_abstract, set_abstract =>
    ast_method_definition_set_abstract; accessibility : Accessibility, accessibility =>
    ast_method_definition_get_accessibility, set_accessibility =>
    ast_method_definition_set_accessibility;
}
wasm_node! {
    PropertyDefinition, property_definition => ast_build_property_definition; decorators
    : SubRange < Decorator >, decorators => ast_property_definition_get_decorators,
    set_decorators => ast_property_definition_set_decorators; key : PropertyKey, key =>
    ast_property_definition_get_key, set_key => ast_property_definition_set_key;
    type_annotation : Option < TsTypeAnnotation >, type_annotation =>
    ast_property_definition_get_type_annotation, set_type_annotation =>
    ast_property_definition_set_type_annotation; value : Option < Expr >, value =>
    ast_property_definition_get_value, set_value => ast_property_definition_set_value;
    computed : bool, computed => ast_property_definition_get_computed, set_computed =>
    ast_property_definition_set_computed; r#static : bool, r#static =>
    ast_property_definition_get_static, set_static => ast_property_definition_set_static;
    accessor : bool, accessor => ast_property_definition_get_accessor, set_accessor =>
    ast_property_definition_set_accessor; declare : bool, declare =>
    ast_property_definition_get_declare, set_declare =>
    ast_property_definition_set_declare; r#override : bool, r#override =>
    ast_property_definition_get_override, set_override =>
    ast_property_definition_set_override; optional : bool, optional =>
    ast_property_definition_get_optional, set_optional =>
    ast_property_definition_set_optional; definite : bool, definite =>
    ast_property_definition_get_definite, set_definite =>
    ast_property_definition_set_definite; readonly : bool, readonly =>
    ast_property_definition_get_readonly, set_readonly =>
    ast_property_definition_set_readonly; r#abstract : bool, r#abstract =>
    ast_property_definition_get_abstract, set_abstract =>
    ast_property_definition_set_abstract; accessibility : Accessibility, accessibility =>
    ast_property_definition_get_accessibility, set_accessibility =>
    ast_property_definition_set_accessibility;
}
wasm_node! {
    StaticBlock, static_block => ast_build_static_block; body : SubRange < Stmt >, body
    => ast_static_block_get_body, set_body => ast_static_block_set_body;
}
wasm_node! {
    Function, function => ast_build_function; function_type : FunctionType, function_type
    => ast_function_get_function_type, set_function_type =>
    ast_function_set_function_type; id : Option < BindingIdentifier >, id =>
    ast_function_get_id, set_id => ast_function_set_id; type_parameters : Option <
    TsTypeParameterDeclaration >, type_parameters => ast_function_get_type_parameters,
    set_type_parameters => ast_function_set_type_parameters; this_param : Option <
    TsThisParameter >, this_param => ast_function_get_this_param, set_this_param =>
    ast_function_set_this_param; params : FormalParameters, params =>
    ast_function_get_params, set_params => ast_function_set_params; return_type : Option
    < TsTypeAnnotation >, return_type => ast_function_get_return_type, set_return_type =>
    ast_function_set_return_type; body : FunctionBody, body => ast_function_get_body,
    set_body => ast_function_set_body; generator : bool, generator =>
    ast_function_get_generator, set_generator => ast_function_set_generator; r#async :
    bool, r#async => ast_function_get_async, set_async => ast_function_set_async;
}
wasm_node! {
    FunctionBody, function_body => ast_build_function_body; directives : SubRange <
    Directive >, directives => ast_function_body_get_directives, set_directives =>
    ast_function_body_set_directives; body : SubRange < Stmt >, body =>
    ast_function_body_get_body, set_body => ast_function_body_set_body;
}
wasm_node! {
    BlockStatement, block_statement => ast_build_block_statement; body : SubRange < Stmt
    >, body => ast_block_statement_get_body, set_body => ast_block_statement_set_body;
}
wasm_node! {
    WhileStatement, while_statement => ast_build_while_statement; test : Expr, test =>
    ast_while_statement_get_test, set_test => ast_while_statement_set_test; body : Stmt,
    body => ast_while_statement_get_body, set_body => ast_while_statement_set_body;
}
wasm_node! {
    DoWhileStatement, do_while_statement => ast_build_do_while_statement; body : Stmt,
    body => ast_do_while_statement_get_body, set_body => ast_do_while_statement_set_body;
    test : Expr, test => ast_do_while_statement_get_test, set_test =>
    ast_do_while_statement_set_test;
}
wasm_node! {
    WithStatement, with_statement => ast_build_with_statement; object : Expr, object =>
    ast_with_statement_get_object, set_object => ast_with_statement_set_object; body :
    Stmt, body => ast_with_statement_get_body, set_body => ast_with_statement_set_body;
}
wasm_node! {
    FormalParameters, formal_parameters => ast_build_formal_parameters; items : SubRange
    < FormalParameterItem >, items => ast_formal_parameters_get_items, set_items =>
    ast_formal_parameters_set_items; rest : Option < FormalParameterRest >, rest =>
    ast_formal_parameters_get_rest, set_rest => ast_formal_parameters_set_rest; kind :
    FormalParameterKind, kind => ast_formal_parameters_get_kind, set_kind =>
    ast_formal_parameters_set_kind;
}
wasm_node! {
    FormalParameter, formal_parameter => ast_build_formal_parameter; decorators :
    SubRange < Decorator >, decorators => ast_formal_parameter_get_decorators,
    set_decorators => ast_formal_parameter_set_decorators; pattern :
    FormalParameterPattern, pattern => ast_formal_parameter_get_pattern, set_pattern =>
    ast_formal_parameter_set_pattern; type_annotation : Option < TsTypeAnnotation >,
    type_annotation => ast_formal_parameter_get_type_annotation, set_type_annotation =>
    ast_formal_parameter_set_type_annotation; initializer : Option < Expr >, initializer
    => ast_formal_parameter_get_initializer, set_initializer =>
    ast_formal_parameter_set_initializer; optional : bool, optional =>
    ast_formal_parameter_get_optional, set_optional => ast_formal_parameter_set_optional;
}
wasm_node! {
    FormalParameterRest, formal_parameter_rest => ast_build_formal_parameter_rest;
    decorators : SubRange < Decorator >, decorators =>
    ast_formal_parameter_rest_get_decorators, set_decorators =>
    ast_formal_parameter_rest_set_decorators; argument : FormalParameterPattern, argument
    => ast_formal_parameter_rest_get_argument, set_argument =>
    ast_formal_parameter_rest_set_argument; type_annotation : Option < TsTypeAnnotation
    >, type_annotation => ast_formal_parameter_rest_get_type_annotation,
    set_type_annotation => ast_formal_parameter_rest_set_type_annotation;
}
wasm_node! {
    ArrayExpression, array_expression => ast_build_array_expression; elements : SubRange
    < Option < Argument > >, elements => ast_array_expression_get_elements, set_elements
    => ast_array_expression_set_elements;
}
wasm_node! {
    ObjectExpression, object_expression => ast_build_object_expression; properties :
    SubRange < ObjectPropertyKind >, properties => ast_object_expression_get_properties,
    set_properties => ast_object_expression_set_properties;
}
wasm_node! {
    SpreadElement, spread_element => ast_build_spread_element; argument : Expr, argument
    => ast_spread_element_get_argument, set_argument => ast_spread_element_set_argument;
}
wasm_node! {
    ObjectProperty, object_property => ast_build_object_property; key : PropertyKey, key
    => ast_object_property_get_key, set_key => ast_object_property_set_key; value : Expr,
    value => ast_object_property_get_value, set_value => ast_object_property_set_value;
    kind : PropertyKind, kind => ast_object_property_get_kind, set_kind =>
    ast_object_property_set_kind; method : bool, method =>
    ast_object_property_get_method, set_method => ast_object_property_set_method;
    shorthand : bool, shorthand => ast_object_property_get_shorthand, set_shorthand =>
    ast_object_property_set_shorthand; computed : bool, computed =>
    ast_object_property_get_computed, set_computed => ast_object_property_set_computed;
}
wasm_node! {
    ParenthesizedExpression, parenthesized_expression =>
    ast_build_parenthesized_expression; expression : Expr, expression =>
    ast_parenthesized_expression_get_expression, set_expression =>
    ast_parenthesized_expression_set_expression;
}
wasm_node! {
    ArrowFunctionExpression, arrow_function_expression =>
    ast_build_arrow_function_expression; expression : bool, expression =>
    ast_arrow_function_expression_get_expression, set_expression =>
    ast_arrow_function_expression_set_expression; r#async : bool, r#async =>
    ast_arrow_function_expression_get_async, set_async =>
    ast_arrow_function_expression_set_async; type_parameters : Option <
    TsTypeParameterDeclaration >, type_parameters =>
    ast_arrow_function_expression_get_type_parameters, set_type_parameters =>
    ast_arrow_function_expression_set_type_parameters; params : FormalParameters, params
    => ast_arrow_function_expression_get_params, set_params =>
    ast_arrow_function_expression_set_params; return_type : Option < TsTypeAnnotation >,
    return_type => ast_arrow_function_expression_get_return_type, set_return_type =>
    ast_arrow_function_expression_set_return_type; body : ArrowFunctionBody, body =>
    ast_arrow_function_expression_get_body, set_body =>
    ast_arrow_function_expression_set_body;
}
wasm_node! {
    SequenceExpression, sequence_expression => ast_build_sequence_expression; expressions
    : SubRange < Expr >, expressions => ast_sequence_expression_get_expressions,
    set_expressions => ast_sequence_expression_set_expressions;
}
wasm_node! {
    MemberExpression, member_expression => ast_build_member_expression; object : Expr,
    object => ast_member_expression_get_object, set_object =>
    ast_member_expression_set_object; property : PropertyKey, property =>
    ast_member_expression_get_property, set_property =>
    ast_member_expression_set_property; computed : bool, computed =>
    ast_member_expression_get_computed, set_computed =>
    ast_member_expression_set_computed; optional : bool, optional =>
    ast_member_expression_get_optional, set_optional =>
    ast_member_expression_set_optional;
}
wasm_node! {
    CallExpression, call_expression => ast_build_call_expression; callee : Expr, callee
    => ast_call_expression_get_callee, set_callee => ast_call_expression_set_callee;
    type_arguments : Option < TsTypeParameterInstantiation >, type_arguments =>
    ast_call_expression_get_type_arguments, set_type_arguments =>
    ast_call_expression_set_type_arguments; arguments : SubRange < Argument >, arguments
    => ast_call_expression_get_arguments, set_arguments =>
    ast_call_expression_set_arguments; optional : bool, optional =>
    ast_call_expression_get_optional, set_optional => ast_call_expression_set_optional;
    pure : bool, pure => ast_call_expression_get_pure, set_pure =>
    ast_call_expression_set_pure;
}
wasm_node! {
    ChainExpression, chain_expression => ast_build_chain_expression; expression : Expr,
    expression => ast_chain_expression_get_expression, set_expression =>
    ast_chain_expression_set_expression;
}
wasm_node! {
    TaggedTemplateExpression, tagged_template_expression =>
    ast_build_tagged_template_expression; tag : Expr, tag =>
    ast_tagged_template_expression_get_tag, set_tag =>
    ast_tagged_template_expression_set_tag; type_arguments : Option <
    TsTypeParameterInstantiation >, type_arguments =>
    ast_tagged_template_expression_get_type_arguments, set_type_arguments =>
    ast_tagged_template_expression_set_type_arguments; quasi : TemplateLiteral, quasi =>
    ast_tagged_template_expression_get_quasi, set_quasi =>
    ast_tagged_template_expression_set_quasi;
}
wasm_node! {
    NewExpression, new_expression => ast_build_new_expression; callee : Expr, callee =>
    ast_new_expression_get_callee, set_callee => ast_new_expression_set_callee;
    type_arguments : Option < TsTypeParameterInstantiation >, type_arguments =>
    ast_new_expression_get_type_arguments, set_type_arguments =>
    ast_new_expression_set_type_arguments; arguments : SubRange < Argument >, arguments
    => ast_new_expression_get_arguments, set_arguments =>
    ast_new_expression_set_arguments;
}
wasm_node! {
    AwaitExpression, await_expression => ast_build_await_expression; argument : Expr,
    argument => ast_await_expression_get_argument, set_argument =>
    ast_await_expression_set_argument;
}
wasm_node! {
    YieldExpression, yield_expression => ast_build_yield_expression; argument : Option <
    Expr >, argument => ast_yield_expression_get_argument, set_argument =>
    ast_yield_expression_set_argument; delegate : bool, delegate =>
    ast_yield_expression_get_delegate, set_delegate => ast_yield_expression_set_delegate;
}
wasm_node! {
    MetaProperty, meta_property => ast_build_meta_property; meta : IdentifierName, meta
    => ast_meta_property_get_meta, set_meta => ast_meta_property_set_meta; property :
    IdentifierName, property => ast_meta_property_get_property, set_property =>
    ast_meta_property_set_property;
}
wasm_node! {
    ImportExpression, import_expression => ast_build_import_expression; source : Expr,
    source => ast_import_expression_get_source, set_source =>
    ast_import_expression_set_source; options : Option < Expr >, options =>
    ast_import_expression_get_options, set_options => ast_import_expression_set_options;
    phase : Option < ImportPhase >, phase => ast_import_expression_get_phase, set_phase
    => ast_import_expression_set_phase; sync : bool, sync =>
    ast_import_expression_get_sync, set_sync => ast_import_expression_set_sync;
}
wasm_node! {
    ImportDeclaration, import_declaration => ast_build_import_declaration; specifiers :
    SubRange < ImportDeclarationSpecifier >, specifiers =>
    ast_import_declaration_get_specifiers, set_specifiers =>
    ast_import_declaration_set_specifiers; source : StringLiteral, source =>
    ast_import_declaration_get_source, set_source => ast_import_declaration_set_source;
    attributes : SubRange < ImportAttribute >, attributes =>
    ast_import_declaration_get_attributes, set_attributes =>
    ast_import_declaration_set_attributes; phase : Option < ImportPhase >, phase =>
    ast_import_declaration_get_phase, set_phase => ast_import_declaration_set_phase;
    import_kind : ImportOrExportKind, import_kind =>
    ast_import_declaration_get_import_kind, set_import_kind =>
    ast_import_declaration_set_import_kind;
}
wasm_node! {
    ImportSpecifier, import_specifier => ast_build_import_specifier; imported :
    ModuleExportName, imported => ast_import_specifier_get_imported, set_imported =>
    ast_import_specifier_set_imported; local : BindingIdentifier, local =>
    ast_import_specifier_get_local, set_local => ast_import_specifier_set_local;
    import_kind : ImportOrExportKind, import_kind =>
    ast_import_specifier_get_import_kind, set_import_kind =>
    ast_import_specifier_set_import_kind;
}
wasm_node! {
    ImportDefaultSpecifier, import_default_specifier =>
    ast_build_import_default_specifier; local : BindingIdentifier, local =>
    ast_import_default_specifier_get_local, set_local =>
    ast_import_default_specifier_set_local;
}
wasm_node! {
    ImportNamespaceSpecifier, import_namespace_specifier =>
    ast_build_import_namespace_specifier; local : BindingIdentifier, local =>
    ast_import_namespace_specifier_get_local, set_local =>
    ast_import_namespace_specifier_set_local;
}
wasm_node! {
    ImportAttribute, import_attribute => ast_build_import_attribute; key :
    ModuleExportName, key => ast_import_attribute_get_key, set_key =>
    ast_import_attribute_set_key; value : StringLiteral, value =>
    ast_import_attribute_get_value, set_value => ast_import_attribute_set_value;
}
wasm_node! {
    ExportNamedDeclaration, export_named_declaration =>
    ast_build_export_named_declaration; declaration : Option < Decl >, declaration =>
    ast_export_named_declaration_get_declaration, set_declaration =>
    ast_export_named_declaration_set_declaration; specifiers : SubRange < ExportSpecifier
    >, specifiers => ast_export_named_declaration_get_specifiers, set_specifiers =>
    ast_export_named_declaration_set_specifiers; source : Option < StringLiteral >,
    source => ast_export_named_declaration_get_source, set_source =>
    ast_export_named_declaration_set_source; attributes : SubRange < ImportAttribute >,
    attributes => ast_export_named_declaration_get_attributes, set_attributes =>
    ast_export_named_declaration_set_attributes; export_kind : ImportOrExportKind,
    export_kind => ast_export_named_declaration_get_export_kind, set_export_kind =>
    ast_export_named_declaration_set_export_kind;
}
wasm_node! {
    ExportDefaultDeclaration, export_default_declaration =>
    ast_build_export_default_declaration; declaration : ExportDefaultDeclarationKind,
    declaration => ast_export_default_declaration_get_declaration, set_declaration =>
    ast_export_default_declaration_set_declaration;
}
wasm_node! {
    ExportAllDeclaration, export_all_declaration => ast_build_export_all_declaration;
    exported : Option < ModuleExportName >, exported =>
    ast_export_all_declaration_get_exported, set_exported =>
    ast_export_all_declaration_set_exported; source : StringLiteral, source =>
    ast_export_all_declaration_get_source, set_source =>
    ast_export_all_declaration_set_source; attributes : SubRange < ImportAttribute >,
    attributes => ast_export_all_declaration_get_attributes, set_attributes =>
    ast_export_all_declaration_set_attributes; export_kind : ImportOrExportKind,
    export_kind => ast_export_all_declaration_get_export_kind, set_export_kind =>
    ast_export_all_declaration_set_export_kind;
}
wasm_node! {
    ExportSpecifier, export_specifier => ast_build_export_specifier; local :
    ModuleExportName, local => ast_export_specifier_get_local, set_local =>
    ast_export_specifier_set_local; exported : ModuleExportName, exported =>
    ast_export_specifier_get_exported, set_exported => ast_export_specifier_set_exported;
    export_kind : ImportOrExportKind, export_kind =>
    ast_export_specifier_get_export_kind, set_export_kind =>
    ast_export_specifier_set_export_kind;
}
wasm_node! {
    Hashbang, hashbang => ast_build_hashbang; value : AstUtf8, value =>
    ast_hashbang_get_value, set_value => ast_hashbang_set_value;
}
wasm_node! {
    TsFunction, ts_function => ast_build_ts_function; id : Option < BindingIdentifier >,
    id => ast_ts_function_get_id, set_id => ast_ts_function_set_id; type_parameters :
    Option < TsTypeParameterDeclaration >, type_parameters =>
    ast_ts_function_get_type_parameters, set_type_parameters =>
    ast_ts_function_set_type_parameters; this_param : Option < TsThisParameter >,
    this_param => ast_ts_function_get_this_param, set_this_param =>
    ast_ts_function_set_this_param; params : FormalParameters, params =>
    ast_ts_function_get_params, set_params => ast_ts_function_set_params; return_type :
    Option < TsTypeAnnotation >, return_type => ast_ts_function_get_return_type,
    set_return_type => ast_ts_function_set_return_type; generator : bool, generator =>
    ast_ts_function_get_generator, set_generator => ast_ts_function_set_generator;
    r#async : bool, r#async => ast_ts_function_get_async, set_async =>
    ast_ts_function_set_async; declare : bool, declare => ast_ts_function_get_declare,
    set_declare => ast_ts_function_set_declare;
}
wasm_node! {
    TsMethodDefinition, ts_method_definition => ast_build_ts_method_definition;
    decorators : SubRange < Decorator >, decorators =>
    ast_ts_method_definition_get_decorators, set_decorators =>
    ast_ts_method_definition_set_decorators; key : PropertyKey, key =>
    ast_ts_method_definition_get_key, set_key => ast_ts_method_definition_set_key; value
    : TsFunction, value => ast_ts_method_definition_get_value, set_value =>
    ast_ts_method_definition_set_value; kind : MethodDefinitionKind, kind =>
    ast_ts_method_definition_get_kind, set_kind => ast_ts_method_definition_set_kind;
    computed : bool, computed => ast_ts_method_definition_get_computed, set_computed =>
    ast_ts_method_definition_set_computed; r#static : bool, r#static =>
    ast_ts_method_definition_get_static, set_static =>
    ast_ts_method_definition_set_static; r#override : bool, r#override =>
    ast_ts_method_definition_get_override, set_override =>
    ast_ts_method_definition_set_override; optional : bool, optional =>
    ast_ts_method_definition_get_optional, set_optional =>
    ast_ts_method_definition_set_optional; r#abstract : bool, r#abstract =>
    ast_ts_method_definition_get_abstract, set_abstract =>
    ast_ts_method_definition_set_abstract; accessibility : Accessibility, accessibility
    => ast_ts_method_definition_get_accessibility, set_accessibility =>
    ast_ts_method_definition_set_accessibility;
}
wasm_node! {
    TsTypeAnnotation, ts_type_annotation => ast_build_ts_type_annotation; type_annotation
    : TsType, type_annotation => ast_ts_type_annotation_get_type_annotation,
    set_type_annotation => ast_ts_type_annotation_set_type_annotation;
}
wasm_node! {
    TsAnyKeyword, ts_any_keyword => ast_build_ts_any_keyword;
}
wasm_node! {
    TsUnknownKeyword, ts_unknown_keyword => ast_build_ts_unknown_keyword;
}
wasm_node! {
    TsNeverKeyword, ts_never_keyword => ast_build_ts_never_keyword;
}
wasm_node! {
    TsVoidKeyword, ts_void_keyword => ast_build_ts_void_keyword;
}
wasm_node! {
    TsNullKeyword, ts_null_keyword => ast_build_ts_null_keyword;
}
wasm_node! {
    TsUndefinedKeyword, ts_undefined_keyword => ast_build_ts_undefined_keyword;
}
wasm_node! {
    TsStringKeyword, ts_string_keyword => ast_build_ts_string_keyword;
}
wasm_node! {
    TsNumberKeyword, ts_number_keyword => ast_build_ts_number_keyword;
}
wasm_node! {
    TsBigIntKeyword, ts_big_int_keyword => ast_build_ts_big_int_keyword;
}
wasm_node! {
    TsBooleanKeyword, ts_boolean_keyword => ast_build_ts_boolean_keyword;
}
wasm_node! {
    TsSymbolKeyword, ts_symbol_keyword => ast_build_ts_symbol_keyword;
}
wasm_node! {
    TsObjectKeyword, ts_object_keyword => ast_build_ts_object_keyword;
}
wasm_node! {
    TsIntrinsicKeyword, ts_intrinsic_keyword => ast_build_ts_intrinsic_keyword;
}
wasm_node! {
    TsThisType, ts_this_type => ast_build_ts_this_type;
}
wasm_node! {
    TsTypeReference, ts_type_reference => ast_build_ts_type_reference; type_name :
    TsTypeName, type_name => ast_ts_type_reference_get_type_name, set_type_name =>
    ast_ts_type_reference_set_type_name; type_arguments : Option <
    TsTypeParameterInstantiation >, type_arguments =>
    ast_ts_type_reference_get_type_arguments, set_type_arguments =>
    ast_ts_type_reference_set_type_arguments;
}
wasm_node! {
    TsQualifiedName, ts_qualified_name => ast_build_ts_qualified_name; left :
    TsQualifiedNameLeft, left => ast_ts_qualified_name_get_left, set_left =>
    ast_ts_qualified_name_set_left; right : IdentifierName, right =>
    ast_ts_qualified_name_get_right, set_right => ast_ts_qualified_name_set_right;
}
wasm_node! {
    TsTypeQuery, ts_type_query => ast_build_ts_type_query; expr_name :
    TsTypeQueryExprName, expr_name => ast_ts_type_query_get_expr_name, set_expr_name =>
    ast_ts_type_query_set_expr_name; type_arguments : Option <
    TsTypeParameterInstantiation >, type_arguments =>
    ast_ts_type_query_get_type_arguments, set_type_arguments =>
    ast_ts_type_query_set_type_arguments;
}
wasm_node! {
    TsImportType, ts_import_type => ast_build_ts_import_type; source : StringLiteral,
    source => ast_ts_import_type_get_source, set_source => ast_ts_import_type_set_source;
    options : Option < Expr >, options => ast_ts_import_type_get_options, set_options =>
    ast_ts_import_type_set_options; qualifier : Option < TsImportTypeQualifier >,
    qualifier => ast_ts_import_type_get_qualifier, set_qualifier =>
    ast_ts_import_type_set_qualifier; type_arguments : Option <
    TsTypeParameterInstantiation >, type_arguments =>
    ast_ts_import_type_get_type_arguments, set_type_arguments =>
    ast_ts_import_type_set_type_arguments;
}
wasm_node! {
    TsTypeParameter, ts_type_parameter => ast_build_ts_type_parameter; name :
    BindingIdentifier, name => ast_ts_type_parameter_get_name, set_name =>
    ast_ts_type_parameter_set_name; constraint : Option < TsType >, constraint =>
    ast_ts_type_parameter_get_constraint, set_constraint =>
    ast_ts_type_parameter_set_constraint; default : Option < TsType >, default =>
    ast_ts_type_parameter_get_default, set_default => ast_ts_type_parameter_set_default;
    r#in : bool, r#in => ast_ts_type_parameter_get_in, set_in =>
    ast_ts_type_parameter_set_in; out : bool, out => ast_ts_type_parameter_get_out,
    set_out => ast_ts_type_parameter_set_out; r#const : bool, r#const =>
    ast_ts_type_parameter_get_const, set_const => ast_ts_type_parameter_set_const;
}
wasm_node! {
    TsTypeParameterDeclaration, ts_type_parameter_declaration =>
    ast_build_ts_type_parameter_declaration; params : SubRange < TsTypeParameter >,
    params => ast_ts_type_parameter_declaration_get_params, set_params =>
    ast_ts_type_parameter_declaration_set_params;
}
wasm_node! {
    TsTypeParameterInstantiation, ts_type_parameter_instantiation =>
    ast_build_ts_type_parameter_instantiation; params : SubRange < TsType >, params =>
    ast_ts_type_parameter_instantiation_get_params, set_params =>
    ast_ts_type_parameter_instantiation_set_params;
}
wasm_node! {
    TsLiteralType, ts_literal_type => ast_build_ts_literal_type; literal : TsLiteral,
    literal => ast_ts_literal_type_get_literal, set_literal =>
    ast_ts_literal_type_set_literal;
}
wasm_node! {
    TsTemplateLiteralType, ts_template_literal_type =>
    ast_build_ts_template_literal_type; quasis : SubRange < TemplateElement >, quasis =>
    ast_ts_template_literal_type_get_quasis, set_quasis =>
    ast_ts_template_literal_type_set_quasis; types : SubRange < TsType >, types =>
    ast_ts_template_literal_type_get_types, set_types =>
    ast_ts_template_literal_type_set_types;
}
wasm_node! {
    TsArrayType, ts_array_type => ast_build_ts_array_type; element_type : TsType,
    element_type => ast_ts_array_type_get_element_type, set_element_type =>
    ast_ts_array_type_set_element_type;
}
wasm_node! {
    TsIndexedAccessType, ts_indexed_access_type => ast_build_ts_indexed_access_type;
    object_type : TsType, object_type => ast_ts_indexed_access_type_get_object_type,
    set_object_type => ast_ts_indexed_access_type_set_object_type; index_type : TsType,
    index_type => ast_ts_indexed_access_type_get_index_type, set_index_type =>
    ast_ts_indexed_access_type_set_index_type;
}
wasm_node! {
    TsTupleType, ts_tuple_type => ast_build_ts_tuple_type; element_types : SubRange <
    TsTupleElement >, element_types => ast_ts_tuple_type_get_element_types,
    set_element_types => ast_ts_tuple_type_set_element_types;
}
wasm_node! {
    TsNamedTupleMember, ts_named_tuple_member => ast_build_ts_named_tuple_member; label :
    IdentifierName, label => ast_ts_named_tuple_member_get_label, set_label =>
    ast_ts_named_tuple_member_set_label; element_type : TsType, element_type =>
    ast_ts_named_tuple_member_get_element_type, set_element_type =>
    ast_ts_named_tuple_member_set_element_type; optional : bool, optional =>
    ast_ts_named_tuple_member_get_optional, set_optional =>
    ast_ts_named_tuple_member_set_optional;
}
wasm_node! {
    TsOptionalType, ts_optional_type => ast_build_ts_optional_type; type_annotation :
    TsType, type_annotation => ast_ts_optional_type_get_type_annotation,
    set_type_annotation => ast_ts_optional_type_set_type_annotation;
}
wasm_node! {
    TsRestType, ts_rest_type => ast_build_ts_rest_type; type_annotation : TsTupleElement,
    type_annotation => ast_ts_rest_type_get_type_annotation, set_type_annotation =>
    ast_ts_rest_type_set_type_annotation;
}
wasm_node! {
    TsJsDocNullableType, ts_js_doc_nullable_type => ast_build_ts_js_doc_nullable_type;
    type_annotation : TsType, type_annotation =>
    ast_ts_js_doc_nullable_type_get_type_annotation, set_type_annotation =>
    ast_ts_js_doc_nullable_type_set_type_annotation; postfix : bool, postfix =>
    ast_ts_js_doc_nullable_type_get_postfix, set_postfix =>
    ast_ts_js_doc_nullable_type_set_postfix;
}
wasm_node! {
    TsJsDocNonNullableType, ts_js_doc_non_nullable_type =>
    ast_build_ts_js_doc_non_nullable_type; type_annotation : TsType, type_annotation =>
    ast_ts_js_doc_non_nullable_type_get_type_annotation, set_type_annotation =>
    ast_ts_js_doc_non_nullable_type_set_type_annotation; postfix : bool, postfix =>
    ast_ts_js_doc_non_nullable_type_get_postfix, set_postfix =>
    ast_ts_js_doc_non_nullable_type_set_postfix;
}
wasm_node! {
    TsJsDocUnknownType, ts_js_doc_unknown_type => ast_build_ts_js_doc_unknown_type;
}
wasm_node! {
    TsUnionType, ts_union_type => ast_build_ts_union_type; types : SubRange < TsType >,
    types => ast_ts_union_type_get_types, set_types => ast_ts_union_type_set_types;
}
wasm_node! {
    TsIntersectionType, ts_intersection_type => ast_build_ts_intersection_type; types :
    SubRange < TsType >, types => ast_ts_intersection_type_get_types, set_types =>
    ast_ts_intersection_type_set_types;
}
wasm_node! {
    TsConditionalType, ts_conditional_type => ast_build_ts_conditional_type; check_type :
    TsType, check_type => ast_ts_conditional_type_get_check_type, set_check_type =>
    ast_ts_conditional_type_set_check_type; extends_type : TsType, extends_type =>
    ast_ts_conditional_type_get_extends_type, set_extends_type =>
    ast_ts_conditional_type_set_extends_type; true_type : TsType, true_type =>
    ast_ts_conditional_type_get_true_type, set_true_type =>
    ast_ts_conditional_type_set_true_type; false_type : TsType, false_type =>
    ast_ts_conditional_type_get_false_type, set_false_type =>
    ast_ts_conditional_type_set_false_type;
}
wasm_node! {
    TsInferType, ts_infer_type => ast_build_ts_infer_type; type_parameter :
    TsTypeParameter, type_parameter => ast_ts_infer_type_get_type_parameter,
    set_type_parameter => ast_ts_infer_type_set_type_parameter;
}
wasm_node! {
    TsTypeOperator, ts_type_operator => ast_build_ts_type_operator; operator :
    TsTypeOperatorKind, operator => ast_ts_type_operator_get_operator, set_operator =>
    ast_ts_type_operator_set_operator; type_annotation : TsType, type_annotation =>
    ast_ts_type_operator_get_type_annotation, set_type_annotation =>
    ast_ts_type_operator_set_type_annotation;
}
wasm_node! {
    TsParenthesizedType, ts_parenthesized_type => ast_build_ts_parenthesized_type;
    type_annotation : TsType, type_annotation =>
    ast_ts_parenthesized_type_get_type_annotation, set_type_annotation =>
    ast_ts_parenthesized_type_set_type_annotation;
}
wasm_node! {
    TsFunctionType, ts_function_type => ast_build_ts_function_type; type_parameters :
    Option < TsTypeParameterDeclaration >, type_parameters =>
    ast_ts_function_type_get_type_parameters, set_type_parameters =>
    ast_ts_function_type_set_type_parameters; this_param : Option < TsThisParameter >,
    this_param => ast_ts_function_type_get_this_param, set_this_param =>
    ast_ts_function_type_set_this_param; params : FormalParameters, params =>
    ast_ts_function_type_get_params, set_params => ast_ts_function_type_set_params;
    return_type : TsTypeAnnotation, return_type => ast_ts_function_type_get_return_type,
    set_return_type => ast_ts_function_type_set_return_type;
}
wasm_node! {
    TsConstructorType, ts_constructor_type => ast_build_ts_constructor_type;
    type_parameters : Option < TsTypeParameterDeclaration >, type_parameters =>
    ast_ts_constructor_type_get_type_parameters, set_type_parameters =>
    ast_ts_constructor_type_set_type_parameters; params : FormalParameters, params =>
    ast_ts_constructor_type_get_params, set_params => ast_ts_constructor_type_set_params;
    return_type : TsTypeAnnotation, return_type =>
    ast_ts_constructor_type_get_return_type, set_return_type =>
    ast_ts_constructor_type_set_return_type; r#abstract : bool, r#abstract =>
    ast_ts_constructor_type_get_abstract, set_abstract =>
    ast_ts_constructor_type_set_abstract;
}
wasm_node! {
    TsTypePredicate, ts_type_predicate => ast_build_ts_type_predicate; parameter_name :
    TsTypePredicateName, parameter_name => ast_ts_type_predicate_get_parameter_name,
    set_parameter_name => ast_ts_type_predicate_set_parameter_name; type_annotation :
    Option < TsTypeAnnotation >, type_annotation =>
    ast_ts_type_predicate_get_type_annotation, set_type_annotation =>
    ast_ts_type_predicate_set_type_annotation; asserts : bool, asserts =>
    ast_ts_type_predicate_get_asserts, set_asserts => ast_ts_type_predicate_set_asserts;
}
wasm_node! {
    TsTypeLiteral, ts_type_literal => ast_build_ts_type_literal; members : SubRange <
    TsTypeElement >, members => ast_ts_type_literal_get_members, set_members =>
    ast_ts_type_literal_set_members;
}
wasm_node! {
    TsMappedType, ts_mapped_type => ast_build_ts_mapped_type; key : BindingIdentifier,
    key => ast_ts_mapped_type_get_key, set_key => ast_ts_mapped_type_set_key; constraint
    : TsType, constraint => ast_ts_mapped_type_get_constraint, set_constraint =>
    ast_ts_mapped_type_set_constraint; name_type : Option < TsType >, name_type =>
    ast_ts_mapped_type_get_name_type, set_name_type => ast_ts_mapped_type_set_name_type;
    type_annotation : Option < TsType >, type_annotation =>
    ast_ts_mapped_type_get_type_annotation, set_type_annotation =>
    ast_ts_mapped_type_set_type_annotation; optional : TsMappedTypeModifier, optional =>
    ast_ts_mapped_type_get_optional, set_optional => ast_ts_mapped_type_set_optional;
    readonly : TsMappedTypeModifier, readonly => ast_ts_mapped_type_get_readonly,
    set_readonly => ast_ts_mapped_type_set_readonly;
}
wasm_node! {
    TsPropertySignature, ts_property_signature => ast_build_ts_property_signature; key :
    PropertyKey, key => ast_ts_property_signature_get_key, set_key =>
    ast_ts_property_signature_set_key; type_annotation : Option < TsTypeAnnotation >,
    type_annotation => ast_ts_property_signature_get_type_annotation, set_type_annotation
    => ast_ts_property_signature_set_type_annotation; computed : bool, computed =>
    ast_ts_property_signature_get_computed, set_computed =>
    ast_ts_property_signature_set_computed; optional : bool, optional =>
    ast_ts_property_signature_get_optional, set_optional =>
    ast_ts_property_signature_set_optional; readonly : bool, readonly =>
    ast_ts_property_signature_get_readonly, set_readonly =>
    ast_ts_property_signature_set_readonly;
}
wasm_node! {
    TsMethodSignature, ts_method_signature => ast_build_ts_method_signature; key :
    PropertyKey, key => ast_ts_method_signature_get_key, set_key =>
    ast_ts_method_signature_set_key; type_parameters : Option <
    TsTypeParameterDeclaration >, type_parameters =>
    ast_ts_method_signature_get_type_parameters, set_type_parameters =>
    ast_ts_method_signature_set_type_parameters; this_param : Option < TsThisParameter >,
    this_param => ast_ts_method_signature_get_this_param, set_this_param =>
    ast_ts_method_signature_set_this_param; params : FormalParameters, params =>
    ast_ts_method_signature_get_params, set_params => ast_ts_method_signature_set_params;
    return_type : Option < TsTypeAnnotation >, return_type =>
    ast_ts_method_signature_get_return_type, set_return_type =>
    ast_ts_method_signature_set_return_type; kind : TsMethodSignatureKind, kind =>
    ast_ts_method_signature_get_kind, set_kind => ast_ts_method_signature_set_kind;
    computed : bool, computed => ast_ts_method_signature_get_computed, set_computed =>
    ast_ts_method_signature_set_computed; optional : bool, optional =>
    ast_ts_method_signature_get_optional, set_optional =>
    ast_ts_method_signature_set_optional;
}
wasm_node! {
    TsCallSignatureDeclaration, ts_call_signature_declaration =>
    ast_build_ts_call_signature_declaration; type_parameters : Option <
    TsTypeParameterDeclaration >, type_parameters =>
    ast_ts_call_signature_declaration_get_type_parameters, set_type_parameters =>
    ast_ts_call_signature_declaration_set_type_parameters; this_param : Option <
    TsThisParameter >, this_param => ast_ts_call_signature_declaration_get_this_param,
    set_this_param => ast_ts_call_signature_declaration_set_this_param; params :
    FormalParameters, params => ast_ts_call_signature_declaration_get_params, set_params
    => ast_ts_call_signature_declaration_set_params; return_type : Option <
    TsTypeAnnotation >, return_type => ast_ts_call_signature_declaration_get_return_type,
    set_return_type => ast_ts_call_signature_declaration_set_return_type;
}
wasm_node! {
    TsConstructSignatureDeclaration, ts_construct_signature_declaration =>
    ast_build_ts_construct_signature_declaration; type_parameters : Option <
    TsTypeParameterDeclaration >, type_parameters =>
    ast_ts_construct_signature_declaration_get_type_parameters, set_type_parameters =>
    ast_ts_construct_signature_declaration_set_type_parameters; params :
    FormalParameters, params => ast_ts_construct_signature_declaration_get_params,
    set_params => ast_ts_construct_signature_declaration_set_params; return_type : Option
    < TsTypeAnnotation >, return_type =>
    ast_ts_construct_signature_declaration_get_return_type, set_return_type =>
    ast_ts_construct_signature_declaration_set_return_type;
}
wasm_node! {
    TsIndexSignature, ts_index_signature => ast_build_ts_index_signature; parameters :
    SubRange < TsIndexSignatureParameter >, parameters =>
    ast_ts_index_signature_get_parameters, set_parameters =>
    ast_ts_index_signature_set_parameters; type_annotation : TsTypeAnnotation,
    type_annotation => ast_ts_index_signature_get_type_annotation, set_type_annotation =>
    ast_ts_index_signature_set_type_annotation; readonly : bool, readonly =>
    ast_ts_index_signature_get_readonly, set_readonly =>
    ast_ts_index_signature_set_readonly; r#static : bool, r#static =>
    ast_ts_index_signature_get_static, set_static => ast_ts_index_signature_set_static;
}
wasm_node! {
    TsTypeAliasDeclaration, ts_type_alias_declaration =>
    ast_build_ts_type_alias_declaration; id : BindingIdentifier, id =>
    ast_ts_type_alias_declaration_get_id, set_id => ast_ts_type_alias_declaration_set_id;
    type_parameters : Option < TsTypeParameterDeclaration >, type_parameters =>
    ast_ts_type_alias_declaration_get_type_parameters, set_type_parameters =>
    ast_ts_type_alias_declaration_set_type_parameters; type_annotation : TsType,
    type_annotation => ast_ts_type_alias_declaration_get_type_annotation,
    set_type_annotation => ast_ts_type_alias_declaration_set_type_annotation; declare :
    bool, declare => ast_ts_type_alias_declaration_get_declare, set_declare =>
    ast_ts_type_alias_declaration_set_declare;
}
wasm_node! {
    TsInterfaceDeclaration, ts_interface_declaration =>
    ast_build_ts_interface_declaration; id : BindingIdentifier, id =>
    ast_ts_interface_declaration_get_id, set_id => ast_ts_interface_declaration_set_id;
    type_parameters : Option < TsTypeParameterDeclaration >, type_parameters =>
    ast_ts_interface_declaration_get_type_parameters, set_type_parameters =>
    ast_ts_interface_declaration_set_type_parameters; extends : SubRange <
    TsInterfaceHeritage >, extends => ast_ts_interface_declaration_get_extends,
    set_extends => ast_ts_interface_declaration_set_extends; body : TsInterfaceBody, body
    => ast_ts_interface_declaration_get_body, set_body =>
    ast_ts_interface_declaration_set_body; declare : bool, declare =>
    ast_ts_interface_declaration_get_declare, set_declare =>
    ast_ts_interface_declaration_set_declare;
}
wasm_node! {
    TsInterfaceBody, ts_interface_body => ast_build_ts_interface_body; body : SubRange <
    TsTypeElement >, body => ast_ts_interface_body_get_body, set_body =>
    ast_ts_interface_body_set_body;
}
wasm_node! {
    TsInterfaceHeritage, ts_interface_heritage => ast_build_ts_interface_heritage;
    expression : Expr, expression => ast_ts_interface_heritage_get_expression,
    set_expression => ast_ts_interface_heritage_set_expression; type_arguments : Option <
    TsTypeParameterInstantiation >, type_arguments =>
    ast_ts_interface_heritage_get_type_arguments, set_type_arguments =>
    ast_ts_interface_heritage_set_type_arguments;
}
wasm_node! {
    TsClassImplements, ts_class_implements => ast_build_ts_class_implements; expression :
    Expr, expression => ast_ts_class_implements_get_expression, set_expression =>
    ast_ts_class_implements_set_expression; type_arguments : Option <
    TsTypeParameterInstantiation >, type_arguments =>
    ast_ts_class_implements_get_type_arguments, set_type_arguments =>
    ast_ts_class_implements_set_type_arguments;
}
wasm_node! {
    TsEnumDeclaration, ts_enum_declaration => ast_build_ts_enum_declaration; id :
    BindingIdentifier, id => ast_ts_enum_declaration_get_id, set_id =>
    ast_ts_enum_declaration_set_id; body : TsEnumBody, body =>
    ast_ts_enum_declaration_get_body, set_body => ast_ts_enum_declaration_set_body;
    is_const : bool, is_const => ast_ts_enum_declaration_get_is_const, set_is_const =>
    ast_ts_enum_declaration_set_is_const; declare : bool, declare =>
    ast_ts_enum_declaration_get_declare, set_declare =>
    ast_ts_enum_declaration_set_declare;
}
wasm_node! {
    TsEnumBody, ts_enum_body => ast_build_ts_enum_body; members : SubRange < TsEnumMember
    >, members => ast_ts_enum_body_get_members, set_members =>
    ast_ts_enum_body_set_members;
}
wasm_node! {
    TsEnumMember, ts_enum_member => ast_build_ts_enum_member; id : TsEnumMemberName, id
    => ast_ts_enum_member_get_id, set_id => ast_ts_enum_member_set_id; initializer :
    Option < Expr >, initializer => ast_ts_enum_member_get_initializer, set_initializer
    => ast_ts_enum_member_set_initializer; computed : bool, computed =>
    ast_ts_enum_member_get_computed, set_computed => ast_ts_enum_member_set_computed;
}
wasm_node! {
    TsModuleDeclaration, ts_module_declaration => ast_build_ts_module_declaration; id :
    TsModuleName, id => ast_ts_module_declaration_get_id, set_id =>
    ast_ts_module_declaration_set_id; attributes : Option < TsTypeLiteral >, attributes
    => ast_ts_module_declaration_get_attributes, set_attributes =>
    ast_ts_module_declaration_set_attributes; body : Option < TsModuleBody >, body =>
    ast_ts_module_declaration_get_body, set_body => ast_ts_module_declaration_set_body;
    kind : TsModuleDeclarationKind, kind => ast_ts_module_declaration_get_kind, set_kind
    => ast_ts_module_declaration_set_kind; declare : bool, declare =>
    ast_ts_module_declaration_get_declare, set_declare =>
    ast_ts_module_declaration_set_declare;
}
wasm_node! {
    TsModuleBlock, ts_module_block => ast_build_ts_module_block; directives : SubRange <
    Directive >, directives => ast_ts_module_block_get_directives, set_directives =>
    ast_ts_module_block_set_directives; body : SubRange < Stmt >, body =>
    ast_ts_module_block_get_body, set_body => ast_ts_module_block_set_body;
}
wasm_node! {
    TsGlobalDeclaration, ts_global_declaration => ast_build_ts_global_declaration; id :
    IdentifierName, id => ast_ts_global_declaration_get_id, set_id =>
    ast_ts_global_declaration_set_id; body : TsModuleBlock, body =>
    ast_ts_global_declaration_get_body, set_body => ast_ts_global_declaration_set_body;
    declare : bool, declare => ast_ts_global_declaration_get_declare, set_declare =>
    ast_ts_global_declaration_set_declare;
}
wasm_node! {
    TsParameterProperty, ts_parameter_property => ast_build_ts_parameter_property;
    decorators : SubRange < Decorator >, decorators =>
    ast_ts_parameter_property_get_decorators, set_decorators =>
    ast_ts_parameter_property_set_decorators; parameter : FormalParameter, parameter =>
    ast_ts_parameter_property_get_parameter, set_parameter =>
    ast_ts_parameter_property_set_parameter; r#override : bool, r#override =>
    ast_ts_parameter_property_get_override, set_override =>
    ast_ts_parameter_property_set_override; readonly : bool, readonly =>
    ast_ts_parameter_property_get_readonly, set_readonly =>
    ast_ts_parameter_property_set_readonly; accessibility : Accessibility, accessibility
    => ast_ts_parameter_property_get_accessibility, set_accessibility =>
    ast_ts_parameter_property_set_accessibility;
}
wasm_node! {
    TsThisParameter, ts_this_parameter => ast_build_ts_this_parameter; type_annotation :
    Option < TsTypeAnnotation >, type_annotation =>
    ast_ts_this_parameter_get_type_annotation, set_type_annotation =>
    ast_ts_this_parameter_set_type_annotation;
}
wasm_node! {
    TsAsExpression, ts_as_expression => ast_build_ts_as_expression; expression : Expr,
    expression => ast_ts_as_expression_get_expression, set_expression =>
    ast_ts_as_expression_set_expression; type_annotation : TsType, type_annotation =>
    ast_ts_as_expression_get_type_annotation, set_type_annotation =>
    ast_ts_as_expression_set_type_annotation;
}
wasm_node! {
    TsSatisfiesExpression, ts_satisfies_expression => ast_build_ts_satisfies_expression;
    expression : Expr, expression => ast_ts_satisfies_expression_get_expression,
    set_expression => ast_ts_satisfies_expression_set_expression; type_annotation :
    TsType, type_annotation => ast_ts_satisfies_expression_get_type_annotation,
    set_type_annotation => ast_ts_satisfies_expression_set_type_annotation;
}
wasm_node! {
    TsTypeAssertion, ts_type_assertion => ast_build_ts_type_assertion; type_annotation :
    TsType, type_annotation => ast_ts_type_assertion_get_type_annotation,
    set_type_annotation => ast_ts_type_assertion_set_type_annotation; expression : Expr,
    expression => ast_ts_type_assertion_get_expression, set_expression =>
    ast_ts_type_assertion_set_expression;
}
wasm_node! {
    TsNonNullExpression, ts_non_null_expression => ast_build_ts_non_null_expression;
    expression : Expr, expression => ast_ts_non_null_expression_get_expression,
    set_expression => ast_ts_non_null_expression_set_expression;
}
wasm_node! {
    TsInstantiationExpression, ts_instantiation_expression =>
    ast_build_ts_instantiation_expression; expression : Expr, expression =>
    ast_ts_instantiation_expression_get_expression, set_expression =>
    ast_ts_instantiation_expression_set_expression; type_arguments :
    TsTypeParameterInstantiation, type_arguments =>
    ast_ts_instantiation_expression_get_type_arguments, set_type_arguments =>
    ast_ts_instantiation_expression_set_type_arguments;
}
wasm_node! {
    TsExportAssignment, ts_export_assignment => ast_build_ts_export_assignment;
    expression : Expr, expression => ast_ts_export_assignment_get_expression,
    set_expression => ast_ts_export_assignment_set_expression;
}
wasm_node! {
    TsNamespaceExportDeclaration, ts_namespace_export_declaration =>
    ast_build_ts_namespace_export_declaration; id : IdentifierName, id =>
    ast_ts_namespace_export_declaration_get_id, set_id =>
    ast_ts_namespace_export_declaration_set_id;
}
wasm_node! {
    TsImportEqualsDeclaration, ts_import_equals_declaration =>
    ast_build_ts_import_equals_declaration; id : BindingIdentifier, id =>
    ast_ts_import_equals_declaration_get_id, set_id =>
    ast_ts_import_equals_declaration_set_id; module_reference : TsModuleReference,
    module_reference => ast_ts_import_equals_declaration_get_module_reference,
    set_module_reference => ast_ts_import_equals_declaration_set_module_reference;
    import_kind : ImportOrExportKind, import_kind =>
    ast_ts_import_equals_declaration_get_import_kind, set_import_kind =>
    ast_ts_import_equals_declaration_set_import_kind;
}
wasm_node! {
    TsExternalModuleReference, ts_external_module_reference =>
    ast_build_ts_external_module_reference; expression : StringLiteral, expression =>
    ast_ts_external_module_reference_get_expression, set_expression =>
    ast_ts_external_module_reference_set_expression;
}
wasm_node! {
    TsIndexSignatureParameter, ts_index_signature_parameter =>
    ast_build_ts_index_signature_parameter; name : BindingIdentifier, name =>
    ast_ts_index_signature_parameter_get_name, set_name =>
    ast_ts_index_signature_parameter_set_name; type_annotation : TsTypeAnnotation,
    type_annotation => ast_ts_index_signature_parameter_get_type_annotation,
    set_type_annotation => ast_ts_index_signature_parameter_set_type_annotation;
}
wasm_node! {
    JsxElement, jsx_element => ast_build_jsx_element; opening_element :
    JsxOpeningElement, opening_element => ast_jsx_element_get_opening_element,
    set_opening_element => ast_jsx_element_set_opening_element; children : SubRange <
    JsxChild >, children => ast_jsx_element_get_children, set_children =>
    ast_jsx_element_set_children; closing_element : Option < JsxClosingElement >,
    closing_element => ast_jsx_element_get_closing_element, set_closing_element =>
    ast_jsx_element_set_closing_element;
}
wasm_node! {
    JsxOpeningElement, jsx_opening_element => ast_build_jsx_opening_element; name :
    JsxElementName, name => ast_jsx_opening_element_get_name, set_name =>
    ast_jsx_opening_element_set_name; type_arguments : Option <
    TsTypeParameterInstantiation >, type_arguments =>
    ast_jsx_opening_element_get_type_arguments, set_type_arguments =>
    ast_jsx_opening_element_set_type_arguments; attributes : SubRange < JsxAttributeItem
    >, attributes => ast_jsx_opening_element_get_attributes, set_attributes =>
    ast_jsx_opening_element_set_attributes; self_closing : bool, self_closing =>
    ast_jsx_opening_element_get_self_closing, set_self_closing =>
    ast_jsx_opening_element_set_self_closing;
}
wasm_node! {
    JsxClosingElement, jsx_closing_element => ast_build_jsx_closing_element; name :
    JsxElementName, name => ast_jsx_closing_element_get_name, set_name =>
    ast_jsx_closing_element_set_name;
}
wasm_node! {
    JsxFragment, jsx_fragment => ast_build_jsx_fragment; opening_fragment :
    JsxOpeningFragment, opening_fragment => ast_jsx_fragment_get_opening_fragment,
    set_opening_fragment => ast_jsx_fragment_set_opening_fragment; children : SubRange <
    JsxChild >, children => ast_jsx_fragment_get_children, set_children =>
    ast_jsx_fragment_set_children; closing_fragment : JsxClosingFragment,
    closing_fragment => ast_jsx_fragment_get_closing_fragment, set_closing_fragment =>
    ast_jsx_fragment_set_closing_fragment;
}
wasm_node! {
    JsxOpeningFragment, jsx_opening_fragment => ast_build_jsx_opening_fragment;
}
wasm_node! {
    JsxClosingFragment, jsx_closing_fragment => ast_build_jsx_closing_fragment;
}
wasm_node! {
    JsxIdentifier, jsx_identifier => ast_build_jsx_identifier; name : AstUtf8, name =>
    ast_jsx_identifier_get_name, set_name => ast_jsx_identifier_set_name;
}
wasm_node! {
    JsxNamespacedName, jsx_namespaced_name => ast_build_jsx_namespaced_name; namespace :
    JsxIdentifier, namespace => ast_jsx_namespaced_name_get_namespace, set_namespace =>
    ast_jsx_namespaced_name_set_namespace; name : JsxIdentifier, name =>
    ast_jsx_namespaced_name_get_name, set_name => ast_jsx_namespaced_name_set_name;
}
wasm_node! {
    JsxMemberExpression, jsx_member_expression => ast_build_jsx_member_expression; object
    : JsxMemberExpressionObject, object => ast_jsx_member_expression_get_object,
    set_object => ast_jsx_member_expression_set_object; property : JsxIdentifier,
    property => ast_jsx_member_expression_get_property, set_property =>
    ast_jsx_member_expression_set_property;
}
wasm_node! {
    JsxAttribute, jsx_attribute => ast_build_jsx_attribute; name : JsxAttributeName, name
    => ast_jsx_attribute_get_name, set_name => ast_jsx_attribute_set_name; value : Option
    < JsxAttributeValue >, value => ast_jsx_attribute_get_value, set_value =>
    ast_jsx_attribute_set_value;
}
wasm_node! {
    JsxSpreadAttribute, jsx_spread_attribute => ast_build_jsx_spread_attribute; argument
    : Expr, argument => ast_jsx_spread_attribute_get_argument, set_argument =>
    ast_jsx_spread_attribute_set_argument;
}
wasm_node! {
    JsxExpressionContainer, jsx_expression_container =>
    ast_build_jsx_expression_container; expression : JsxExpression, expression =>
    ast_jsx_expression_container_get_expression, set_expression =>
    ast_jsx_expression_container_set_expression;
}
wasm_node! {
    JsxEmptyExpression, jsx_empty_expression => ast_build_jsx_empty_expression;
}
wasm_node! {
    JsxText, jsx_text => ast_build_jsx_text; value : AstUtf8, value =>
    ast_jsx_text_get_value, set_value => ast_jsx_text_set_value;
}
wasm_node! {
    JsxSpreadChild, jsx_spread_child => ast_build_jsx_spread_child; expression : Expr,
    expression => ast_jsx_spread_child_get_expression, set_expression =>
    ast_jsx_spread_child_set_expression;
}
