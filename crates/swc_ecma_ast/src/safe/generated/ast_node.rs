#![allow(unused)]
use crate::safe::{Ast, Key};
use crate::{AstNode, NodeId, NodeKind, ast::*};
#[repr(C, u32)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum StmtData<'id> {
    BlockStatement(Key<'id, BlockStatement>) = 1u32,
    BreakStatement(Key<'id, BreakStatement>) = 2u32,
    ContinueStatement(Key<'id, ContinueStatement>) = 3u32,
    DebuggerStatement(Key<'id, DebuggerStatement>) = 4u32,
    DoWhileStatement(Key<'id, DoWhileStatement>) = 5u32,
    EmptyStatement(Key<'id, EmptyStatement>) = 6u32,
    ExpressionStatement(Key<'id, ExpressionStatement>) = 7u32,
    ForInStatement(Key<'id, ForInStatement>) = 8u32,
    ForOfStatement(Key<'id, ForOfStatement>) = 9u32,
    ForStatement(Key<'id, ForStatement>) = 10u32,
    IfStatement(Key<'id, IfStatement>) = 11u32,
    LabeledStatement(Key<'id, LabeledStatement>) = 12u32,
    ReturnStatement(Key<'id, ReturnStatement>) = 13u32,
    SwitchStatement(Key<'id, SwitchStatement>) = 14u32,
    ThrowStatement(Key<'id, ThrowStatement>) = 15u32,
    TryStatement(Key<'id, TryStatement>) = 16u32,
    WhileStatement(Key<'id, WhileStatement>) = 17u32,
    WithStatement(Key<'id, WithStatement>) = 18u32,
    Declaration(Key<'id, Decl>) = 19u32,
    ImportDeclaration(Key<'id, ImportDeclaration>) = 20u32,
    ExportNamedDeclaration(Key<'id, ExportNamedDeclaration>) = 21u32,
    ExportDefaultDeclaration(Key<'id, ExportDefaultDeclaration>) = 22u32,
    ExportAllDeclaration(Key<'id, ExportAllDeclaration>) = 23u32,
    TsExportAssignment(Key<'id, TsExportAssignment>) = 24u32,
    TsNamespaceExportDeclaration(Key<'id, TsNamespaceExportDeclaration>) = 25u32,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum DeclData<'id> {
    VariableDeclaration(Key<'id, VariableDeclaration>) = NodeKind::VariableDeclaration as u8,
    Function(Key<'id, Function>) = NodeKind::Function as u8,
    Class(Key<'id, Class>) = NodeKind::Class as u8,
    TsFunction(Key<'id, TsFunction>) = NodeKind::TsFunction as u8,
    TsTypeAliasDeclaration(Key<'id, TsTypeAliasDeclaration>) =
        NodeKind::TsTypeAliasDeclaration as u8,
    TsInterfaceDeclaration(Key<'id, TsInterfaceDeclaration>) =
        NodeKind::TsInterfaceDeclaration as u8,
    TsEnumDeclaration(Key<'id, TsEnumDeclaration>) = NodeKind::TsEnumDeclaration as u8,
    TsModuleDeclaration(Key<'id, TsModuleDeclaration>) = NodeKind::TsModuleDeclaration as u8,
    TsGlobalDeclaration(Key<'id, TsGlobalDeclaration>) = NodeKind::TsGlobalDeclaration as u8,
    TsImportEqualsDeclaration(Key<'id, TsImportEqualsDeclaration>) =
        NodeKind::TsImportEqualsDeclaration as u8,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum ExprData<'id> {
    IdentifierReference(Key<'id, IdentifierReference>) = NodeKind::IdentifierReference as u8,
    ThisExpression(Key<'id, ThisExpression>) = NodeKind::ThisExpression as u8,
    Super(Key<'id, Super>) = NodeKind::Super as u8,
    MetaProperty(Key<'id, MetaProperty>) = NodeKind::MetaProperty as u8,
    StringLiteral(Key<'id, StringLiteral>) = NodeKind::StringLiteral as u8,
    NumericLiteral(Key<'id, NumericLiteral>) = NodeKind::NumericLiteral as u8,
    BigIntLiteral(Key<'id, BigIntLiteral>) = NodeKind::BigIntLiteral as u8,
    BooleanLiteral(Key<'id, BooleanLiteral>) = NodeKind::BooleanLiteral as u8,
    NullLiteral(Key<'id, NullLiteral>) = NodeKind::NullLiteral as u8,
    RegExpLiteral(Key<'id, RegExpLiteral>) = NodeKind::RegExpLiteral as u8,
    TemplateLiteral(Key<'id, TemplateLiteral>) = NodeKind::TemplateLiteral as u8,
    BinaryExpression(Key<'id, BinaryExpression>) = NodeKind::BinaryExpression as u8,
    LogicalExpression(Key<'id, LogicalExpression>) = NodeKind::LogicalExpression as u8,
    UnaryExpression(Key<'id, UnaryExpression>) = NodeKind::UnaryExpression as u8,
    UpdateExpression(Key<'id, UpdateExpression>) = NodeKind::UpdateExpression as u8,
    AssignmentExpression(Key<'id, AssignmentExpression>) = NodeKind::AssignmentExpression as u8,
    ConditionalExpression(Key<'id, ConditionalExpression>) = NodeKind::ConditionalExpression as u8,
    SequenceExpression(Key<'id, SequenceExpression>) = NodeKind::SequenceExpression as u8,
    MemberExpression(Key<'id, MemberExpression>) = NodeKind::MemberExpression as u8,
    CallExpression(Key<'id, CallExpression>) = NodeKind::CallExpression as u8,
    ChainExpression(Key<'id, ChainExpression>) = NodeKind::ChainExpression as u8,
    NewExpression(Key<'id, NewExpression>) = NodeKind::NewExpression as u8,
    TaggedTemplateExpression(Key<'id, TaggedTemplateExpression>) =
        NodeKind::TaggedTemplateExpression as u8,
    ArrowFunctionExpression(Key<'id, ArrowFunctionExpression>) =
        NodeKind::ArrowFunctionExpression as u8,
    ArrayExpression(Key<'id, ArrayExpression>) = NodeKind::ArrayExpression as u8,
    ObjectExpression(Key<'id, ObjectExpression>) = NodeKind::ObjectExpression as u8,
    ParenthesizedExpression(Key<'id, ParenthesizedExpression>) =
        NodeKind::ParenthesizedExpression as u8,
    Function(Key<'id, Function>) = NodeKind::Function as u8,
    Class(Key<'id, Class>) = NodeKind::Class as u8,
    ImportExpression(Key<'id, ImportExpression>) = NodeKind::ImportExpression as u8,
    AwaitExpression(Key<'id, AwaitExpression>) = NodeKind::AwaitExpression as u8,
    YieldExpression(Key<'id, YieldExpression>) = NodeKind::YieldExpression as u8,
    PrivateIdentifier(Key<'id, PrivateIdentifier>) = NodeKind::PrivateIdentifier as u8,
    TsAsExpression(Key<'id, TsAsExpression>) = NodeKind::TsAsExpression as u8,
    TsSatisfiesExpression(Key<'id, TsSatisfiesExpression>) = NodeKind::TsSatisfiesExpression as u8,
    TsTypeAssertion(Key<'id, TsTypeAssertion>) = NodeKind::TsTypeAssertion as u8,
    TsNonNullExpression(Key<'id, TsNonNullExpression>) = NodeKind::TsNonNullExpression as u8,
    TsInstantiationExpression(Key<'id, TsInstantiationExpression>) =
        NodeKind::TsInstantiationExpression as u8,
    JsxElement(Key<'id, JsxElement>) = NodeKind::JsxElement as u8,
    JsxFragment(Key<'id, JsxFragment>) = NodeKind::JsxFragment as u8,
}
#[repr(C, u32)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum BindingPatternData<'id> {
    BindingIdentifier(Key<'id, BindingIdentifier>) = 1u32,
    SimpleAssignmentTarget(Key<'id, SimpleAssignmentTarget>) = 2u32,
    AssignmentPattern(Key<'id, AssignmentPattern>) = 3u32,
    BindingRestElement(Key<'id, BindingRestElement>) = 4u32,
    ArrayPattern(Key<'id, ArrayPattern>) = 5u32,
    ObjectPattern(Key<'id, ObjectPattern>) = 6u32,
}
#[repr(C, u32)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum AssignmentTargetData<'id> {
    SimpleAssignmentTarget(Key<'id, SimpleAssignmentTarget>) = 1u32,
    ArrayAssignmentTarget(Key<'id, ArrayPattern>) = 2u32,
    ObjectAssignmentTarget(Key<'id, ObjectPattern>) = 3u32,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum SimpleAssignmentTargetData<'id> {
    IdentifierReference(Key<'id, IdentifierReference>) = NodeKind::IdentifierReference as u8,
    MemberExpression(Key<'id, MemberExpression>) = NodeKind::MemberExpression as u8,
    TsAsExpression(Key<'id, TsAsExpression>) = NodeKind::TsAsExpression as u8,
    TsSatisfiesExpression(Key<'id, TsSatisfiesExpression>) = NodeKind::TsSatisfiesExpression as u8,
    TsTypeAssertion(Key<'id, TsTypeAssertion>) = NodeKind::TsTypeAssertion as u8,
    TsNonNullExpression(Key<'id, TsNonNullExpression>) = NodeKind::TsNonNullExpression as u8,
}
#[repr(C, u32)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum PropertyKeyData<'id> {
    IdentifierName(Key<'id, IdentifierName>) = 1u32,
    Expr(Key<'id, Expr>) = 2u32,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum ModuleExportNameData<'id> {
    IdentifierName(Key<'id, IdentifierName>) = NodeKind::IdentifierName as u8,
    StringLiteral(Key<'id, StringLiteral>) = NodeKind::StringLiteral as u8,
}
#[repr(C, u32)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum ArgumentData<'id> {
    Expr(Key<'id, Expr>) = 1u32,
    SpreadElement(Key<'id, SpreadElement>) = 2u32,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum ObjectPropertyKindData<'id> {
    ObjectProperty(Key<'id, ObjectProperty>) = NodeKind::ObjectProperty as u8,
    SpreadElement(Key<'id, SpreadElement>) = NodeKind::SpreadElement as u8,
}
#[repr(C, u32)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum ForStatementInitData<'id> {
    VariableDeclaration(Key<'id, VariableDeclaration>) = 1u32,
    Expr(Key<'id, Expr>) = 2u32,
}
#[repr(C, u32)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum ForStatementLeftData<'id> {
    VariableDeclaration(Key<'id, VariableDeclaration>) = 1u32,
    AssignmentTarget(Key<'id, AssignmentTarget>) = 2u32,
}
#[repr(C, u32)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum ArrowFunctionBodyData<'id> {
    FunctionBody(Key<'id, FunctionBody>) = 1u32,
    Expr(Key<'id, Expr>) = 2u32,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum FormalParameterItemData<'id> {
    FormalParameter(Key<'id, FormalParameter>) = NodeKind::FormalParameter as u8,
    TsParameterProperty(Key<'id, TsParameterProperty>) = NodeKind::TsParameterProperty as u8,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum FormalParameterPatternData<'id> {
    BindingIdentifier(Key<'id, BindingIdentifier>) = NodeKind::BindingIdentifier as u8,
    ArrayPattern(Key<'id, ArrayPattern>) = NodeKind::ArrayPattern as u8,
    ObjectPattern(Key<'id, ObjectPattern>) = NodeKind::ObjectPattern as u8,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum ClassElementData<'id> {
    MethodDefinition(Key<'id, MethodDefinition>) = NodeKind::MethodDefinition as u8,
    PropertyDefinition(Key<'id, PropertyDefinition>) = NodeKind::PropertyDefinition as u8,
    StaticBlock(Key<'id, StaticBlock>) = NodeKind::StaticBlock as u8,
    TsMethodDefinition(Key<'id, TsMethodDefinition>) = NodeKind::TsMethodDefinition as u8,
    TsIndexSignature(Key<'id, TsIndexSignature>) = NodeKind::TsIndexSignature as u8,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum ImportDeclarationSpecifierData<'id> {
    ImportSpecifier(Key<'id, ImportSpecifier>) = NodeKind::ImportSpecifier as u8,
    ImportDefaultSpecifier(Key<'id, ImportDefaultSpecifier>) =
        NodeKind::ImportDefaultSpecifier as u8,
    ImportNamespaceSpecifier(Key<'id, ImportNamespaceSpecifier>) =
        NodeKind::ImportNamespaceSpecifier as u8,
}
#[repr(C, u32)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum ExportDefaultDeclarationKindData<'id> {
    Expr(Key<'id, Expr>) = 1u32,
    Function(Key<'id, Function>) = 2u32,
    Class(Key<'id, Class>) = 3u32,
    TsFunction(Key<'id, TsFunction>) = 4u32,
    TsInterfaceDeclaration(Key<'id, TsInterfaceDeclaration>) = 5u32,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum TsTypeData<'id> {
    TsAnyKeyword(Key<'id, TsAnyKeyword>) = NodeKind::TsAnyKeyword as u8,
    TsUnknownKeyword(Key<'id, TsUnknownKeyword>) = NodeKind::TsUnknownKeyword as u8,
    TsNeverKeyword(Key<'id, TsNeverKeyword>) = NodeKind::TsNeverKeyword as u8,
    TsVoidKeyword(Key<'id, TsVoidKeyword>) = NodeKind::TsVoidKeyword as u8,
    TsNullKeyword(Key<'id, TsNullKeyword>) = NodeKind::TsNullKeyword as u8,
    TsUndefinedKeyword(Key<'id, TsUndefinedKeyword>) = NodeKind::TsUndefinedKeyword as u8,
    TsStringKeyword(Key<'id, TsStringKeyword>) = NodeKind::TsStringKeyword as u8,
    TsNumberKeyword(Key<'id, TsNumberKeyword>) = NodeKind::TsNumberKeyword as u8,
    TsBigIntKeyword(Key<'id, TsBigIntKeyword>) = NodeKind::TsBigIntKeyword as u8,
    TsBooleanKeyword(Key<'id, TsBooleanKeyword>) = NodeKind::TsBooleanKeyword as u8,
    TsSymbolKeyword(Key<'id, TsSymbolKeyword>) = NodeKind::TsSymbolKeyword as u8,
    TsObjectKeyword(Key<'id, TsObjectKeyword>) = NodeKind::TsObjectKeyword as u8,
    TsIntrinsicKeyword(Key<'id, TsIntrinsicKeyword>) = NodeKind::TsIntrinsicKeyword as u8,
    TsThisType(Key<'id, TsThisType>) = NodeKind::TsThisType as u8,
    TsTypeReference(Key<'id, TsTypeReference>) = NodeKind::TsTypeReference as u8,
    TsTypeQuery(Key<'id, TsTypeQuery>) = NodeKind::TsTypeQuery as u8,
    TsImportType(Key<'id, TsImportType>) = NodeKind::TsImportType as u8,
    TsLiteralType(Key<'id, TsLiteralType>) = NodeKind::TsLiteralType as u8,
    TsTemplateLiteralType(Key<'id, TsTemplateLiteralType>) = NodeKind::TsTemplateLiteralType as u8,
    TsArrayType(Key<'id, TsArrayType>) = NodeKind::TsArrayType as u8,
    TsIndexedAccessType(Key<'id, TsIndexedAccessType>) = NodeKind::TsIndexedAccessType as u8,
    TsTupleType(Key<'id, TsTupleType>) = NodeKind::TsTupleType as u8,
    TsOptionalType(Key<'id, TsOptionalType>) = NodeKind::TsOptionalType as u8,
    TsRestType(Key<'id, TsRestType>) = NodeKind::TsRestType as u8,
    TsJsDocNullableType(Key<'id, TsJsDocNullableType>) = NodeKind::TsJsDocNullableType as u8,
    TsJsDocNonNullableType(Key<'id, TsJsDocNonNullableType>) =
        NodeKind::TsJsDocNonNullableType as u8,
    TsJsDocUnknownType(Key<'id, TsJsDocUnknownType>) = NodeKind::TsJsDocUnknownType as u8,
    TsUnionType(Key<'id, TsUnionType>) = NodeKind::TsUnionType as u8,
    TsIntersectionType(Key<'id, TsIntersectionType>) = NodeKind::TsIntersectionType as u8,
    TsConditionalType(Key<'id, TsConditionalType>) = NodeKind::TsConditionalType as u8,
    TsInferType(Key<'id, TsInferType>) = NodeKind::TsInferType as u8,
    TsTypeOperator(Key<'id, TsTypeOperator>) = NodeKind::TsTypeOperator as u8,
    TsParenthesizedType(Key<'id, TsParenthesizedType>) = NodeKind::TsParenthesizedType as u8,
    TsFunctionType(Key<'id, TsFunctionType>) = NodeKind::TsFunctionType as u8,
    TsConstructorType(Key<'id, TsConstructorType>) = NodeKind::TsConstructorType as u8,
    TsTypePredicate(Key<'id, TsTypePredicate>) = NodeKind::TsTypePredicate as u8,
    TsTypeLiteral(Key<'id, TsTypeLiteral>) = NodeKind::TsTypeLiteral as u8,
    TsMappedType(Key<'id, TsMappedType>) = NodeKind::TsMappedType as u8,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum TsTypeNameData<'id> {
    IdentifierReference(Key<'id, IdentifierReference>) = NodeKind::IdentifierReference as u8,
    TsQualifiedName(Key<'id, TsQualifiedName>) = NodeKind::TsQualifiedName as u8,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum TsQualifiedNameLeftData<'id> {
    IdentifierReference(Key<'id, IdentifierReference>) = NodeKind::IdentifierReference as u8,
    IdentifierName(Key<'id, IdentifierName>) = NodeKind::IdentifierName as u8,
    BindingIdentifier(Key<'id, BindingIdentifier>) = NodeKind::BindingIdentifier as u8,
    ThisExpression(Key<'id, ThisExpression>) = NodeKind::ThisExpression as u8,
    TsQualifiedName(Key<'id, TsQualifiedName>) = NodeKind::TsQualifiedName as u8,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum TsImportTypeQualifierData<'id> {
    IdentifierName(Key<'id, IdentifierName>) = NodeKind::IdentifierName as u8,
    TsQualifiedName(Key<'id, TsQualifiedName>) = NodeKind::TsQualifiedName as u8,
}
#[repr(C, u32)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum TsTypeQueryExprNameData<'id> {
    TsTypeName(Key<'id, TsTypeName>) = 1u32,
    ThisExpression(Key<'id, ThisExpression>) = 2u32,
    TsImportType(Key<'id, TsImportType>) = 3u32,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum TsLiteralData<'id> {
    StringLiteral(Key<'id, StringLiteral>) = NodeKind::StringLiteral as u8,
    NumericLiteral(Key<'id, NumericLiteral>) = NodeKind::NumericLiteral as u8,
    BigIntLiteral(Key<'id, BigIntLiteral>) = NodeKind::BigIntLiteral as u8,
    BooleanLiteral(Key<'id, BooleanLiteral>) = NodeKind::BooleanLiteral as u8,
    TemplateLiteral(Key<'id, TemplateLiteral>) = NodeKind::TemplateLiteral as u8,
    UnaryExpression(Key<'id, UnaryExpression>) = NodeKind::UnaryExpression as u8,
}
#[repr(C, u32)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum TsTupleElementData<'id> {
    TsType(Key<'id, TsType>) = 1u32,
    TsNamedTupleMember(Key<'id, TsNamedTupleMember>) = 2u32,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum TsTypeElementData<'id> {
    TsPropertySignature(Key<'id, TsPropertySignature>) = NodeKind::TsPropertySignature as u8,
    TsMethodSignature(Key<'id, TsMethodSignature>) = NodeKind::TsMethodSignature as u8,
    TsCallSignatureDeclaration(Key<'id, TsCallSignatureDeclaration>) =
        NodeKind::TsCallSignatureDeclaration as u8,
    TsConstructSignatureDeclaration(Key<'id, TsConstructSignatureDeclaration>) =
        NodeKind::TsConstructSignatureDeclaration as u8,
    TsIndexSignature(Key<'id, TsIndexSignature>) = NodeKind::TsIndexSignature as u8,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum TsTypePredicateNameData<'id> {
    IdentifierName(Key<'id, IdentifierName>) = NodeKind::IdentifierName as u8,
    TsThisType(Key<'id, TsThisType>) = NodeKind::TsThisType as u8,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum TsEnumMemberNameData<'id> {
    IdentifierName(Key<'id, IdentifierName>) = NodeKind::IdentifierName as u8,
    StringLiteral(Key<'id, StringLiteral>) = NodeKind::StringLiteral as u8,
    TemplateLiteral(Key<'id, TemplateLiteral>) = NodeKind::TemplateLiteral as u8,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum TsModuleNameData<'id> {
    BindingIdentifier(Key<'id, BindingIdentifier>) = NodeKind::BindingIdentifier as u8,
    StringLiteral(Key<'id, StringLiteral>) = NodeKind::StringLiteral as u8,
    TsQualifiedName(Key<'id, TsQualifiedName>) = NodeKind::TsQualifiedName as u8,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum TsModuleBodyData<'id> {
    TsModuleBlock(Key<'id, TsModuleBlock>) = NodeKind::TsModuleBlock as u8,
    TsModuleDeclaration(Key<'id, TsModuleDeclaration>) = NodeKind::TsModuleDeclaration as u8,
}
#[repr(C, u32)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum TsModuleReferenceData<'id> {
    TsTypeName(Key<'id, TsTypeName>) = 1u32,
    TsExternalModuleReference(Key<'id, TsExternalModuleReference>) = 2u32,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum JsxElementNameData<'id> {
    JsxIdentifier(Key<'id, JsxIdentifier>) = NodeKind::JsxIdentifier as u8,
    JsxNamespacedName(Key<'id, JsxNamespacedName>) = NodeKind::JsxNamespacedName as u8,
    JsxMemberExpression(Key<'id, JsxMemberExpression>) = NodeKind::JsxMemberExpression as u8,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum JsxMemberExpressionObjectData<'id> {
    JsxIdentifier(Key<'id, JsxIdentifier>) = NodeKind::JsxIdentifier as u8,
    JsxMemberExpression(Key<'id, JsxMemberExpression>) = NodeKind::JsxMemberExpression as u8,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum JsxAttributeNameData<'id> {
    JsxIdentifier(Key<'id, JsxIdentifier>) = NodeKind::JsxIdentifier as u8,
    JsxNamespacedName(Key<'id, JsxNamespacedName>) = NodeKind::JsxNamespacedName as u8,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum JsxAttributeItemData<'id> {
    JsxAttribute(Key<'id, JsxAttribute>) = NodeKind::JsxAttribute as u8,
    JsxSpreadAttribute(Key<'id, JsxSpreadAttribute>) = NodeKind::JsxSpreadAttribute as u8,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum JsxAttributeValueData<'id> {
    StringLiteral(Key<'id, StringLiteral>) = NodeKind::StringLiteral as u8,
    JsxExpressionContainer(Key<'id, JsxExpressionContainer>) =
        NodeKind::JsxExpressionContainer as u8,
    JsxElement(Key<'id, JsxElement>) = NodeKind::JsxElement as u8,
    JsxFragment(Key<'id, JsxFragment>) = NodeKind::JsxFragment as u8,
}
#[repr(C, u32)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum JsxExpressionData<'id> {
    Expr(Key<'id, Expr>) = 1u32,
    JsxEmptyExpression(Key<'id, JsxEmptyExpression>) = 2u32,
}
#[repr(C, u8)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum JsxChildData<'id> {
    JsxText(Key<'id, JsxText>) = NodeKind::JsxText as u8,
    JsxExpressionContainer(Key<'id, JsxExpressionContainer>) =
        NodeKind::JsxExpressionContainer as u8,
    JsxSpreadChild(Key<'id, JsxSpreadChild>) = NodeKind::JsxSpreadChild as u8,
    JsxElement(Key<'id, JsxElement>) = NodeKind::JsxElement as u8,
    JsxFragment(Key<'id, JsxFragment>) = NodeKind::JsxFragment as u8,
}
#[repr(C)]
struct AstEnumDataRepr<'id> {
    kind: NodeKind,
    node_id: Key<'id, NodeId>,
}
/// Branded typed wrapper for the concrete node stored at a node ID.
#[repr(C, u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NodeKindData<'id> {
    Program(Key<'id, Program>) = NodeKind::Program as u8,
    Super(Key<'id, Super>) = NodeKind::Super as u8,
    ThisExpression(Key<'id, ThisExpression>) = NodeKind::ThisExpression as u8,
    StringLiteral(Key<'id, StringLiteral>) = NodeKind::StringLiteral as u8,
    NumericLiteral(Key<'id, NumericLiteral>) = NodeKind::NumericLiteral as u8,
    BigIntLiteral(Key<'id, BigIntLiteral>) = NodeKind::BigIntLiteral as u8,
    BooleanLiteral(Key<'id, BooleanLiteral>) = NodeKind::BooleanLiteral as u8,
    NullLiteral(Key<'id, NullLiteral>) = NodeKind::NullLiteral as u8,
    RegExpLiteral(Key<'id, RegExpLiteral>) = NodeKind::RegExpLiteral as u8,
    TemplateLiteral(Key<'id, TemplateLiteral>) = NodeKind::TemplateLiteral as u8,
    TemplateElement(Key<'id, TemplateElement>) = NodeKind::TemplateElement as u8,
    IdentifierReference(Key<'id, IdentifierReference>) = NodeKind::IdentifierReference as u8,
    PrivateIdentifier(Key<'id, PrivateIdentifier>) = NodeKind::PrivateIdentifier as u8,
    BindingIdentifier(Key<'id, BindingIdentifier>) = NodeKind::BindingIdentifier as u8,
    IdentifierName(Key<'id, IdentifierName>) = NodeKind::IdentifierName as u8,
    LabelIdentifier(Key<'id, LabelIdentifier>) = NodeKind::LabelIdentifier as u8,
    AssignmentPattern(Key<'id, AssignmentPattern>) = NodeKind::AssignmentPattern as u8,
    BindingRestElement(Key<'id, BindingRestElement>) = NodeKind::BindingRestElement as u8,
    ArrayPattern(Key<'id, ArrayPattern>) = NodeKind::ArrayPattern as u8,
    ObjectPattern(Key<'id, ObjectPattern>) = NodeKind::ObjectPattern as u8,
    BindingProperty(Key<'id, BindingProperty>) = NodeKind::BindingProperty as u8,
    BinaryExpression(Key<'id, BinaryExpression>) = NodeKind::BinaryExpression as u8,
    LogicalExpression(Key<'id, LogicalExpression>) = NodeKind::LogicalExpression as u8,
    ConditionalExpression(Key<'id, ConditionalExpression>) = NodeKind::ConditionalExpression as u8,
    UnaryExpression(Key<'id, UnaryExpression>) = NodeKind::UnaryExpression as u8,
    UpdateExpression(Key<'id, UpdateExpression>) = NodeKind::UpdateExpression as u8,
    AssignmentExpression(Key<'id, AssignmentExpression>) = NodeKind::AssignmentExpression as u8,
    VariableDeclaration(Key<'id, VariableDeclaration>) = NodeKind::VariableDeclaration as u8,
    VariableDeclarator(Key<'id, VariableDeclarator>) = NodeKind::VariableDeclarator as u8,
    IfStatement(Key<'id, IfStatement>) = NodeKind::IfStatement as u8,
    SwitchStatement(Key<'id, SwitchStatement>) = NodeKind::SwitchStatement as u8,
    SwitchCase(Key<'id, SwitchCase>) = NodeKind::SwitchCase as u8,
    ForStatement(Key<'id, ForStatement>) = NodeKind::ForStatement as u8,
    ForInStatement(Key<'id, ForInStatement>) = NodeKind::ForInStatement as u8,
    ForOfStatement(Key<'id, ForOfStatement>) = NodeKind::ForOfStatement as u8,
    TryStatement(Key<'id, TryStatement>) = NodeKind::TryStatement as u8,
    CatchClause(Key<'id, CatchClause>) = NodeKind::CatchClause as u8,
    BreakStatement(Key<'id, BreakStatement>) = NodeKind::BreakStatement as u8,
    ContinueStatement(Key<'id, ContinueStatement>) = NodeKind::ContinueStatement as u8,
    LabeledStatement(Key<'id, LabeledStatement>) = NodeKind::LabeledStatement as u8,
    ExpressionStatement(Key<'id, ExpressionStatement>) = NodeKind::ExpressionStatement as u8,
    ReturnStatement(Key<'id, ReturnStatement>) = NodeKind::ReturnStatement as u8,
    ThrowStatement(Key<'id, ThrowStatement>) = NodeKind::ThrowStatement as u8,
    DebuggerStatement(Key<'id, DebuggerStatement>) = NodeKind::DebuggerStatement as u8,
    EmptyStatement(Key<'id, EmptyStatement>) = NodeKind::EmptyStatement as u8,
    Directive(Key<'id, Directive>) = NodeKind::Directive as u8,
    Decorator(Key<'id, Decorator>) = NodeKind::Decorator as u8,
    Class(Key<'id, Class>) = NodeKind::Class as u8,
    ClassBody(Key<'id, ClassBody>) = NodeKind::ClassBody as u8,
    MethodDefinition(Key<'id, MethodDefinition>) = NodeKind::MethodDefinition as u8,
    PropertyDefinition(Key<'id, PropertyDefinition>) = NodeKind::PropertyDefinition as u8,
    StaticBlock(Key<'id, StaticBlock>) = NodeKind::StaticBlock as u8,
    Function(Key<'id, Function>) = NodeKind::Function as u8,
    FunctionBody(Key<'id, FunctionBody>) = NodeKind::FunctionBody as u8,
    BlockStatement(Key<'id, BlockStatement>) = NodeKind::BlockStatement as u8,
    WhileStatement(Key<'id, WhileStatement>) = NodeKind::WhileStatement as u8,
    DoWhileStatement(Key<'id, DoWhileStatement>) = NodeKind::DoWhileStatement as u8,
    WithStatement(Key<'id, WithStatement>) = NodeKind::WithStatement as u8,
    FormalParameters(Key<'id, FormalParameters>) = NodeKind::FormalParameters as u8,
    FormalParameter(Key<'id, FormalParameter>) = NodeKind::FormalParameter as u8,
    FormalParameterRest(Key<'id, FormalParameterRest>) = NodeKind::FormalParameterRest as u8,
    ArrayExpression(Key<'id, ArrayExpression>) = NodeKind::ArrayExpression as u8,
    ObjectExpression(Key<'id, ObjectExpression>) = NodeKind::ObjectExpression as u8,
    SpreadElement(Key<'id, SpreadElement>) = NodeKind::SpreadElement as u8,
    ObjectProperty(Key<'id, ObjectProperty>) = NodeKind::ObjectProperty as u8,
    ParenthesizedExpression(Key<'id, ParenthesizedExpression>) =
        NodeKind::ParenthesizedExpression as u8,
    ArrowFunctionExpression(Key<'id, ArrowFunctionExpression>) =
        NodeKind::ArrowFunctionExpression as u8,
    SequenceExpression(Key<'id, SequenceExpression>) = NodeKind::SequenceExpression as u8,
    MemberExpression(Key<'id, MemberExpression>) = NodeKind::MemberExpression as u8,
    CallExpression(Key<'id, CallExpression>) = NodeKind::CallExpression as u8,
    ChainExpression(Key<'id, ChainExpression>) = NodeKind::ChainExpression as u8,
    TaggedTemplateExpression(Key<'id, TaggedTemplateExpression>) =
        NodeKind::TaggedTemplateExpression as u8,
    NewExpression(Key<'id, NewExpression>) = NodeKind::NewExpression as u8,
    AwaitExpression(Key<'id, AwaitExpression>) = NodeKind::AwaitExpression as u8,
    YieldExpression(Key<'id, YieldExpression>) = NodeKind::YieldExpression as u8,
    MetaProperty(Key<'id, MetaProperty>) = NodeKind::MetaProperty as u8,
    ImportExpression(Key<'id, ImportExpression>) = NodeKind::ImportExpression as u8,
    ImportDeclaration(Key<'id, ImportDeclaration>) = NodeKind::ImportDeclaration as u8,
    ImportSpecifier(Key<'id, ImportSpecifier>) = NodeKind::ImportSpecifier as u8,
    ImportDefaultSpecifier(Key<'id, ImportDefaultSpecifier>) =
        NodeKind::ImportDefaultSpecifier as u8,
    ImportNamespaceSpecifier(Key<'id, ImportNamespaceSpecifier>) =
        NodeKind::ImportNamespaceSpecifier as u8,
    ImportAttribute(Key<'id, ImportAttribute>) = NodeKind::ImportAttribute as u8,
    ExportNamedDeclaration(Key<'id, ExportNamedDeclaration>) =
        NodeKind::ExportNamedDeclaration as u8,
    ExportDefaultDeclaration(Key<'id, ExportDefaultDeclaration>) =
        NodeKind::ExportDefaultDeclaration as u8,
    ExportAllDeclaration(Key<'id, ExportAllDeclaration>) = NodeKind::ExportAllDeclaration as u8,
    ExportSpecifier(Key<'id, ExportSpecifier>) = NodeKind::ExportSpecifier as u8,
    Hashbang(Key<'id, Hashbang>) = NodeKind::Hashbang as u8,
    TsFunction(Key<'id, TsFunction>) = NodeKind::TsFunction as u8,
    TsMethodDefinition(Key<'id, TsMethodDefinition>) = NodeKind::TsMethodDefinition as u8,
    TsTypeAnnotation(Key<'id, TsTypeAnnotation>) = NodeKind::TsTypeAnnotation as u8,
    TsAnyKeyword(Key<'id, TsAnyKeyword>) = NodeKind::TsAnyKeyword as u8,
    TsUnknownKeyword(Key<'id, TsUnknownKeyword>) = NodeKind::TsUnknownKeyword as u8,
    TsNeverKeyword(Key<'id, TsNeverKeyword>) = NodeKind::TsNeverKeyword as u8,
    TsVoidKeyword(Key<'id, TsVoidKeyword>) = NodeKind::TsVoidKeyword as u8,
    TsNullKeyword(Key<'id, TsNullKeyword>) = NodeKind::TsNullKeyword as u8,
    TsUndefinedKeyword(Key<'id, TsUndefinedKeyword>) = NodeKind::TsUndefinedKeyword as u8,
    TsStringKeyword(Key<'id, TsStringKeyword>) = NodeKind::TsStringKeyword as u8,
    TsNumberKeyword(Key<'id, TsNumberKeyword>) = NodeKind::TsNumberKeyword as u8,
    TsBigIntKeyword(Key<'id, TsBigIntKeyword>) = NodeKind::TsBigIntKeyword as u8,
    TsBooleanKeyword(Key<'id, TsBooleanKeyword>) = NodeKind::TsBooleanKeyword as u8,
    TsSymbolKeyword(Key<'id, TsSymbolKeyword>) = NodeKind::TsSymbolKeyword as u8,
    TsObjectKeyword(Key<'id, TsObjectKeyword>) = NodeKind::TsObjectKeyword as u8,
    TsIntrinsicKeyword(Key<'id, TsIntrinsicKeyword>) = NodeKind::TsIntrinsicKeyword as u8,
    TsThisType(Key<'id, TsThisType>) = NodeKind::TsThisType as u8,
    TsTypeReference(Key<'id, TsTypeReference>) = NodeKind::TsTypeReference as u8,
    TsQualifiedName(Key<'id, TsQualifiedName>) = NodeKind::TsQualifiedName as u8,
    TsTypeQuery(Key<'id, TsTypeQuery>) = NodeKind::TsTypeQuery as u8,
    TsImportType(Key<'id, TsImportType>) = NodeKind::TsImportType as u8,
    TsTypeParameter(Key<'id, TsTypeParameter>) = NodeKind::TsTypeParameter as u8,
    TsTypeParameterDeclaration(Key<'id, TsTypeParameterDeclaration>) =
        NodeKind::TsTypeParameterDeclaration as u8,
    TsTypeParameterInstantiation(Key<'id, TsTypeParameterInstantiation>) =
        NodeKind::TsTypeParameterInstantiation as u8,
    TsLiteralType(Key<'id, TsLiteralType>) = NodeKind::TsLiteralType as u8,
    TsTemplateLiteralType(Key<'id, TsTemplateLiteralType>) = NodeKind::TsTemplateLiteralType as u8,
    TsArrayType(Key<'id, TsArrayType>) = NodeKind::TsArrayType as u8,
    TsIndexedAccessType(Key<'id, TsIndexedAccessType>) = NodeKind::TsIndexedAccessType as u8,
    TsTupleType(Key<'id, TsTupleType>) = NodeKind::TsTupleType as u8,
    TsNamedTupleMember(Key<'id, TsNamedTupleMember>) = NodeKind::TsNamedTupleMember as u8,
    TsOptionalType(Key<'id, TsOptionalType>) = NodeKind::TsOptionalType as u8,
    TsRestType(Key<'id, TsRestType>) = NodeKind::TsRestType as u8,
    TsJsDocNullableType(Key<'id, TsJsDocNullableType>) = NodeKind::TsJsDocNullableType as u8,
    TsJsDocNonNullableType(Key<'id, TsJsDocNonNullableType>) =
        NodeKind::TsJsDocNonNullableType as u8,
    TsJsDocUnknownType(Key<'id, TsJsDocUnknownType>) = NodeKind::TsJsDocUnknownType as u8,
    TsUnionType(Key<'id, TsUnionType>) = NodeKind::TsUnionType as u8,
    TsIntersectionType(Key<'id, TsIntersectionType>) = NodeKind::TsIntersectionType as u8,
    TsConditionalType(Key<'id, TsConditionalType>) = NodeKind::TsConditionalType as u8,
    TsInferType(Key<'id, TsInferType>) = NodeKind::TsInferType as u8,
    TsTypeOperator(Key<'id, TsTypeOperator>) = NodeKind::TsTypeOperator as u8,
    TsParenthesizedType(Key<'id, TsParenthesizedType>) = NodeKind::TsParenthesizedType as u8,
    TsFunctionType(Key<'id, TsFunctionType>) = NodeKind::TsFunctionType as u8,
    TsConstructorType(Key<'id, TsConstructorType>) = NodeKind::TsConstructorType as u8,
    TsTypePredicate(Key<'id, TsTypePredicate>) = NodeKind::TsTypePredicate as u8,
    TsTypeLiteral(Key<'id, TsTypeLiteral>) = NodeKind::TsTypeLiteral as u8,
    TsMappedType(Key<'id, TsMappedType>) = NodeKind::TsMappedType as u8,
    TsPropertySignature(Key<'id, TsPropertySignature>) = NodeKind::TsPropertySignature as u8,
    TsMethodSignature(Key<'id, TsMethodSignature>) = NodeKind::TsMethodSignature as u8,
    TsCallSignatureDeclaration(Key<'id, TsCallSignatureDeclaration>) =
        NodeKind::TsCallSignatureDeclaration as u8,
    TsConstructSignatureDeclaration(Key<'id, TsConstructSignatureDeclaration>) =
        NodeKind::TsConstructSignatureDeclaration as u8,
    TsIndexSignature(Key<'id, TsIndexSignature>) = NodeKind::TsIndexSignature as u8,
    TsTypeAliasDeclaration(Key<'id, TsTypeAliasDeclaration>) =
        NodeKind::TsTypeAliasDeclaration as u8,
    TsInterfaceDeclaration(Key<'id, TsInterfaceDeclaration>) =
        NodeKind::TsInterfaceDeclaration as u8,
    TsInterfaceBody(Key<'id, TsInterfaceBody>) = NodeKind::TsInterfaceBody as u8,
    TsInterfaceHeritage(Key<'id, TsInterfaceHeritage>) = NodeKind::TsInterfaceHeritage as u8,
    TsClassImplements(Key<'id, TsClassImplements>) = NodeKind::TsClassImplements as u8,
    TsEnumDeclaration(Key<'id, TsEnumDeclaration>) = NodeKind::TsEnumDeclaration as u8,
    TsEnumBody(Key<'id, TsEnumBody>) = NodeKind::TsEnumBody as u8,
    TsEnumMember(Key<'id, TsEnumMember>) = NodeKind::TsEnumMember as u8,
    TsModuleDeclaration(Key<'id, TsModuleDeclaration>) = NodeKind::TsModuleDeclaration as u8,
    TsModuleBlock(Key<'id, TsModuleBlock>) = NodeKind::TsModuleBlock as u8,
    TsGlobalDeclaration(Key<'id, TsGlobalDeclaration>) = NodeKind::TsGlobalDeclaration as u8,
    TsParameterProperty(Key<'id, TsParameterProperty>) = NodeKind::TsParameterProperty as u8,
    TsThisParameter(Key<'id, TsThisParameter>) = NodeKind::TsThisParameter as u8,
    TsAsExpression(Key<'id, TsAsExpression>) = NodeKind::TsAsExpression as u8,
    TsSatisfiesExpression(Key<'id, TsSatisfiesExpression>) = NodeKind::TsSatisfiesExpression as u8,
    TsTypeAssertion(Key<'id, TsTypeAssertion>) = NodeKind::TsTypeAssertion as u8,
    TsNonNullExpression(Key<'id, TsNonNullExpression>) = NodeKind::TsNonNullExpression as u8,
    TsInstantiationExpression(Key<'id, TsInstantiationExpression>) =
        NodeKind::TsInstantiationExpression as u8,
    TsExportAssignment(Key<'id, TsExportAssignment>) = NodeKind::TsExportAssignment as u8,
    TsNamespaceExportDeclaration(Key<'id, TsNamespaceExportDeclaration>) =
        NodeKind::TsNamespaceExportDeclaration as u8,
    TsImportEqualsDeclaration(Key<'id, TsImportEqualsDeclaration>) =
        NodeKind::TsImportEqualsDeclaration as u8,
    TsExternalModuleReference(Key<'id, TsExternalModuleReference>) =
        NodeKind::TsExternalModuleReference as u8,
    TsIndexSignatureParameter(Key<'id, TsIndexSignatureParameter>) =
        NodeKind::TsIndexSignatureParameter as u8,
    JsxElement(Key<'id, JsxElement>) = NodeKind::JsxElement as u8,
    JsxOpeningElement(Key<'id, JsxOpeningElement>) = NodeKind::JsxOpeningElement as u8,
    JsxClosingElement(Key<'id, JsxClosingElement>) = NodeKind::JsxClosingElement as u8,
    JsxFragment(Key<'id, JsxFragment>) = NodeKind::JsxFragment as u8,
    JsxOpeningFragment(Key<'id, JsxOpeningFragment>) = NodeKind::JsxOpeningFragment as u8,
    JsxClosingFragment(Key<'id, JsxClosingFragment>) = NodeKind::JsxClosingFragment as u8,
    JsxIdentifier(Key<'id, JsxIdentifier>) = NodeKind::JsxIdentifier as u8,
    JsxNamespacedName(Key<'id, JsxNamespacedName>) = NodeKind::JsxNamespacedName as u8,
    JsxMemberExpression(Key<'id, JsxMemberExpression>) = NodeKind::JsxMemberExpression as u8,
    JsxAttribute(Key<'id, JsxAttribute>) = NodeKind::JsxAttribute as u8,
    JsxSpreadAttribute(Key<'id, JsxSpreadAttribute>) = NodeKind::JsxSpreadAttribute as u8,
    JsxExpressionContainer(Key<'id, JsxExpressionContainer>) =
        NodeKind::JsxExpressionContainer as u8,
    JsxEmptyExpression(Key<'id, JsxEmptyExpression>) = NodeKind::JsxEmptyExpression as u8,
    JsxText(Key<'id, JsxText>) = NodeKind::JsxText as u8,
    JsxSpreadChild(Key<'id, JsxSpreadChild>) = NodeKind::JsxSpreadChild as u8,
}
impl<'id> NodeKindData<'id> {
    #[inline(always)]
    pub fn node_id(self) -> Key<'id, NodeId> {
        unsafe { std::mem::transmute::<Self, AstEnumDataRepr<'id>>(self).node_id }
    }
}
impl<'id> Key<'id, Stmt> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn BlockStatement(node: Key<'id, BlockStatement>) -> Self {
        Self::new(Stmt::BlockStatement(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn BreakStatement(node: Key<'id, BreakStatement>) -> Self {
        Self::new(Stmt::BreakStatement(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ContinueStatement(node: Key<'id, ContinueStatement>) -> Self {
        Self::new(Stmt::ContinueStatement(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn DebuggerStatement(node: Key<'id, DebuggerStatement>) -> Self {
        Self::new(Stmt::DebuggerStatement(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn DoWhileStatement(node: Key<'id, DoWhileStatement>) -> Self {
        Self::new(Stmt::DoWhileStatement(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn EmptyStatement(node: Key<'id, EmptyStatement>) -> Self {
        Self::new(Stmt::EmptyStatement(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ExpressionStatement(node: Key<'id, ExpressionStatement>) -> Self {
        Self::new(Stmt::ExpressionStatement(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ForInStatement(node: Key<'id, ForInStatement>) -> Self {
        Self::new(Stmt::ForInStatement(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ForOfStatement(node: Key<'id, ForOfStatement>) -> Self {
        Self::new(Stmt::ForOfStatement(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ForStatement(node: Key<'id, ForStatement>) -> Self {
        Self::new(Stmt::ForStatement(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn IfStatement(node: Key<'id, IfStatement>) -> Self {
        Self::new(Stmt::IfStatement(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn LabeledStatement(node: Key<'id, LabeledStatement>) -> Self {
        Self::new(Stmt::LabeledStatement(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ReturnStatement(node: Key<'id, ReturnStatement>) -> Self {
        Self::new(Stmt::ReturnStatement(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn SwitchStatement(node: Key<'id, SwitchStatement>) -> Self {
        Self::new(Stmt::SwitchStatement(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ThrowStatement(node: Key<'id, ThrowStatement>) -> Self {
        Self::new(Stmt::ThrowStatement(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TryStatement(node: Key<'id, TryStatement>) -> Self {
        Self::new(Stmt::TryStatement(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn WhileStatement(node: Key<'id, WhileStatement>) -> Self {
        Self::new(Stmt::WhileStatement(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn WithStatement(node: Key<'id, WithStatement>) -> Self {
        Self::new(Stmt::WithStatement(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn Declaration(node: Key<'id, Decl>) -> Self {
        Self::new(Stmt::Declaration(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ImportDeclaration(node: Key<'id, ImportDeclaration>) -> Self {
        Self::new(Stmt::ImportDeclaration(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ExportNamedDeclaration(node: Key<'id, ExportNamedDeclaration>) -> Self {
        Self::new(Stmt::ExportNamedDeclaration(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ExportDefaultDeclaration(node: Key<'id, ExportDefaultDeclaration>) -> Self {
        Self::new(Stmt::ExportDefaultDeclaration(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ExportAllDeclaration(node: Key<'id, ExportAllDeclaration>) -> Self {
        Self::new(Stmt::ExportAllDeclaration(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsExportAssignment(node: Key<'id, TsExportAssignment>) -> Self {
        Self::new(Stmt::TsExportAssignment(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsNamespaceExportDeclaration(node: Key<'id, TsNamespaceExportDeclaration>) -> Self {
        Self::new(Stmt::TsNamespaceExportDeclaration(node.raw))
    }
}
impl<'id> Key<'id, Decl> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn VariableDeclaration(node: Key<'id, VariableDeclaration>) -> Self {
        Self::new(Decl::VariableDeclaration(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn Function(node: Key<'id, Function>) -> Self {
        Self::new(Decl::Function(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn Class(node: Key<'id, Class>) -> Self {
        Self::new(Decl::Class(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsFunction(node: Key<'id, TsFunction>) -> Self {
        Self::new(Decl::TsFunction(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsTypeAliasDeclaration(node: Key<'id, TsTypeAliasDeclaration>) -> Self {
        Self::new(Decl::TsTypeAliasDeclaration(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsInterfaceDeclaration(node: Key<'id, TsInterfaceDeclaration>) -> Self {
        Self::new(Decl::TsInterfaceDeclaration(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsEnumDeclaration(node: Key<'id, TsEnumDeclaration>) -> Self {
        Self::new(Decl::TsEnumDeclaration(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsModuleDeclaration(node: Key<'id, TsModuleDeclaration>) -> Self {
        Self::new(Decl::TsModuleDeclaration(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsGlobalDeclaration(node: Key<'id, TsGlobalDeclaration>) -> Self {
        Self::new(Decl::TsGlobalDeclaration(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsImportEqualsDeclaration(node: Key<'id, TsImportEqualsDeclaration>) -> Self {
        Self::new(Decl::TsImportEqualsDeclaration(node.raw))
    }
}
impl<'id> Key<'id, Expr> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn IdentifierReference(node: Key<'id, IdentifierReference>) -> Self {
        Self::new(Expr::IdentifierReference(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ThisExpression(node: Key<'id, ThisExpression>) -> Self {
        Self::new(Expr::ThisExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn Super(node: Key<'id, Super>) -> Self {
        Self::new(Expr::Super(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn MetaProperty(node: Key<'id, MetaProperty>) -> Self {
        Self::new(Expr::MetaProperty(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn StringLiteral(node: Key<'id, StringLiteral>) -> Self {
        Self::new(Expr::StringLiteral(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn NumericLiteral(node: Key<'id, NumericLiteral>) -> Self {
        Self::new(Expr::NumericLiteral(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn BigIntLiteral(node: Key<'id, BigIntLiteral>) -> Self {
        Self::new(Expr::BigIntLiteral(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn BooleanLiteral(node: Key<'id, BooleanLiteral>) -> Self {
        Self::new(Expr::BooleanLiteral(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn NullLiteral(node: Key<'id, NullLiteral>) -> Self {
        Self::new(Expr::NullLiteral(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn RegExpLiteral(node: Key<'id, RegExpLiteral>) -> Self {
        Self::new(Expr::RegExpLiteral(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TemplateLiteral(node: Key<'id, TemplateLiteral>) -> Self {
        Self::new(Expr::TemplateLiteral(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn BinaryExpression(node: Key<'id, BinaryExpression>) -> Self {
        Self::new(Expr::BinaryExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn LogicalExpression(node: Key<'id, LogicalExpression>) -> Self {
        Self::new(Expr::LogicalExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn UnaryExpression(node: Key<'id, UnaryExpression>) -> Self {
        Self::new(Expr::UnaryExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn UpdateExpression(node: Key<'id, UpdateExpression>) -> Self {
        Self::new(Expr::UpdateExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn AssignmentExpression(node: Key<'id, AssignmentExpression>) -> Self {
        Self::new(Expr::AssignmentExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ConditionalExpression(node: Key<'id, ConditionalExpression>) -> Self {
        Self::new(Expr::ConditionalExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn SequenceExpression(node: Key<'id, SequenceExpression>) -> Self {
        Self::new(Expr::SequenceExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn MemberExpression(node: Key<'id, MemberExpression>) -> Self {
        Self::new(Expr::MemberExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn CallExpression(node: Key<'id, CallExpression>) -> Self {
        Self::new(Expr::CallExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ChainExpression(node: Key<'id, ChainExpression>) -> Self {
        Self::new(Expr::ChainExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn NewExpression(node: Key<'id, NewExpression>) -> Self {
        Self::new(Expr::NewExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TaggedTemplateExpression(node: Key<'id, TaggedTemplateExpression>) -> Self {
        Self::new(Expr::TaggedTemplateExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ArrowFunctionExpression(node: Key<'id, ArrowFunctionExpression>) -> Self {
        Self::new(Expr::ArrowFunctionExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ArrayExpression(node: Key<'id, ArrayExpression>) -> Self {
        Self::new(Expr::ArrayExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ObjectExpression(node: Key<'id, ObjectExpression>) -> Self {
        Self::new(Expr::ObjectExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ParenthesizedExpression(node: Key<'id, ParenthesizedExpression>) -> Self {
        Self::new(Expr::ParenthesizedExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn Function(node: Key<'id, Function>) -> Self {
        Self::new(Expr::Function(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn Class(node: Key<'id, Class>) -> Self {
        Self::new(Expr::Class(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ImportExpression(node: Key<'id, ImportExpression>) -> Self {
        Self::new(Expr::ImportExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn AwaitExpression(node: Key<'id, AwaitExpression>) -> Self {
        Self::new(Expr::AwaitExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn YieldExpression(node: Key<'id, YieldExpression>) -> Self {
        Self::new(Expr::YieldExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn PrivateIdentifier(node: Key<'id, PrivateIdentifier>) -> Self {
        Self::new(Expr::PrivateIdentifier(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsAsExpression(node: Key<'id, TsAsExpression>) -> Self {
        Self::new(Expr::TsAsExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsSatisfiesExpression(node: Key<'id, TsSatisfiesExpression>) -> Self {
        Self::new(Expr::TsSatisfiesExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsTypeAssertion(node: Key<'id, TsTypeAssertion>) -> Self {
        Self::new(Expr::TsTypeAssertion(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsNonNullExpression(node: Key<'id, TsNonNullExpression>) -> Self {
        Self::new(Expr::TsNonNullExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsInstantiationExpression(node: Key<'id, TsInstantiationExpression>) -> Self {
        Self::new(Expr::TsInstantiationExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn JsxElement(node: Key<'id, JsxElement>) -> Self {
        Self::new(Expr::JsxElement(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn JsxFragment(node: Key<'id, JsxFragment>) -> Self {
        Self::new(Expr::JsxFragment(node.raw))
    }
}
impl<'id> Key<'id, BindingPattern> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn BindingIdentifier(node: Key<'id, BindingIdentifier>) -> Self {
        Self::new(BindingPattern::BindingIdentifier(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn SimpleAssignmentTarget(node: Key<'id, SimpleAssignmentTarget>) -> Self {
        Self::new(BindingPattern::SimpleAssignmentTarget(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn AssignmentPattern(node: Key<'id, AssignmentPattern>) -> Self {
        Self::new(BindingPattern::AssignmentPattern(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn BindingRestElement(node: Key<'id, BindingRestElement>) -> Self {
        Self::new(BindingPattern::BindingRestElement(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ArrayPattern(node: Key<'id, ArrayPattern>) -> Self {
        Self::new(BindingPattern::ArrayPattern(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ObjectPattern(node: Key<'id, ObjectPattern>) -> Self {
        Self::new(BindingPattern::ObjectPattern(node.raw))
    }
}
impl<'id> Key<'id, AssignmentTarget> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn SimpleAssignmentTarget(node: Key<'id, SimpleAssignmentTarget>) -> Self {
        Self::new(AssignmentTarget::SimpleAssignmentTarget(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ArrayAssignmentTarget(node: Key<'id, ArrayPattern>) -> Self {
        Self::new(AssignmentTarget::ArrayAssignmentTarget(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ObjectAssignmentTarget(node: Key<'id, ObjectPattern>) -> Self {
        Self::new(AssignmentTarget::ObjectAssignmentTarget(node.raw))
    }
}
impl<'id> Key<'id, SimpleAssignmentTarget> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn IdentifierReference(node: Key<'id, IdentifierReference>) -> Self {
        Self::new(SimpleAssignmentTarget::IdentifierReference(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn MemberExpression(node: Key<'id, MemberExpression>) -> Self {
        Self::new(SimpleAssignmentTarget::MemberExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsAsExpression(node: Key<'id, TsAsExpression>) -> Self {
        Self::new(SimpleAssignmentTarget::TsAsExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsSatisfiesExpression(node: Key<'id, TsSatisfiesExpression>) -> Self {
        Self::new(SimpleAssignmentTarget::TsSatisfiesExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsTypeAssertion(node: Key<'id, TsTypeAssertion>) -> Self {
        Self::new(SimpleAssignmentTarget::TsTypeAssertion(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsNonNullExpression(node: Key<'id, TsNonNullExpression>) -> Self {
        Self::new(SimpleAssignmentTarget::TsNonNullExpression(node.raw))
    }
}
impl<'id> Key<'id, PropertyKey> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn IdentifierName(node: Key<'id, IdentifierName>) -> Self {
        Self::new(PropertyKey::IdentifierName(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn Expr(node: Key<'id, Expr>) -> Self {
        Self::new(PropertyKey::Expr(node.raw))
    }
}
impl<'id> Key<'id, ModuleExportName> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn IdentifierName(node: Key<'id, IdentifierName>) -> Self {
        Self::new(ModuleExportName::IdentifierName(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn StringLiteral(node: Key<'id, StringLiteral>) -> Self {
        Self::new(ModuleExportName::StringLiteral(node.raw))
    }
}
impl<'id> Key<'id, Argument> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn Expr(node: Key<'id, Expr>) -> Self {
        Self::new(Argument::Expr(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn SpreadElement(node: Key<'id, SpreadElement>) -> Self {
        Self::new(Argument::SpreadElement(node.raw))
    }
}
impl<'id> Key<'id, ObjectPropertyKind> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ObjectProperty(node: Key<'id, ObjectProperty>) -> Self {
        Self::new(ObjectPropertyKind::ObjectProperty(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn SpreadElement(node: Key<'id, SpreadElement>) -> Self {
        Self::new(ObjectPropertyKind::SpreadElement(node.raw))
    }
}
impl<'id> Key<'id, ForStatementInit> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn VariableDeclaration(node: Key<'id, VariableDeclaration>) -> Self {
        Self::new(ForStatementInit::VariableDeclaration(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn Expr(node: Key<'id, Expr>) -> Self {
        Self::new(ForStatementInit::Expr(node.raw))
    }
}
impl<'id> Key<'id, ForStatementLeft> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn VariableDeclaration(node: Key<'id, VariableDeclaration>) -> Self {
        Self::new(ForStatementLeft::VariableDeclaration(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn AssignmentTarget(node: Key<'id, AssignmentTarget>) -> Self {
        Self::new(ForStatementLeft::AssignmentTarget(node.raw))
    }
}
impl<'id> Key<'id, ArrowFunctionBody> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn FunctionBody(node: Key<'id, FunctionBody>) -> Self {
        Self::new(ArrowFunctionBody::FunctionBody(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn Expr(node: Key<'id, Expr>) -> Self {
        Self::new(ArrowFunctionBody::Expr(node.raw))
    }
}
impl<'id> Key<'id, FormalParameterItem> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn FormalParameter(node: Key<'id, FormalParameter>) -> Self {
        Self::new(FormalParameterItem::FormalParameter(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsParameterProperty(node: Key<'id, TsParameterProperty>) -> Self {
        Self::new(FormalParameterItem::TsParameterProperty(node.raw))
    }
}
impl<'id> Key<'id, FormalParameterPattern> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn BindingIdentifier(node: Key<'id, BindingIdentifier>) -> Self {
        Self::new(FormalParameterPattern::BindingIdentifier(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ArrayPattern(node: Key<'id, ArrayPattern>) -> Self {
        Self::new(FormalParameterPattern::ArrayPattern(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ObjectPattern(node: Key<'id, ObjectPattern>) -> Self {
        Self::new(FormalParameterPattern::ObjectPattern(node.raw))
    }
}
impl<'id> Key<'id, ClassElement> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn MethodDefinition(node: Key<'id, MethodDefinition>) -> Self {
        Self::new(ClassElement::MethodDefinition(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn PropertyDefinition(node: Key<'id, PropertyDefinition>) -> Self {
        Self::new(ClassElement::PropertyDefinition(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn StaticBlock(node: Key<'id, StaticBlock>) -> Self {
        Self::new(ClassElement::StaticBlock(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsMethodDefinition(node: Key<'id, TsMethodDefinition>) -> Self {
        Self::new(ClassElement::TsMethodDefinition(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsIndexSignature(node: Key<'id, TsIndexSignature>) -> Self {
        Self::new(ClassElement::TsIndexSignature(node.raw))
    }
}
impl<'id> Key<'id, ImportDeclarationSpecifier> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ImportSpecifier(node: Key<'id, ImportSpecifier>) -> Self {
        Self::new(ImportDeclarationSpecifier::ImportSpecifier(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ImportDefaultSpecifier(node: Key<'id, ImportDefaultSpecifier>) -> Self {
        Self::new(ImportDeclarationSpecifier::ImportDefaultSpecifier(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ImportNamespaceSpecifier(node: Key<'id, ImportNamespaceSpecifier>) -> Self {
        Self::new(ImportDeclarationSpecifier::ImportNamespaceSpecifier(
            node.raw,
        ))
    }
}
impl<'id> Key<'id, ExportDefaultDeclarationKind> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn Expr(node: Key<'id, Expr>) -> Self {
        Self::new(ExportDefaultDeclarationKind::Expr(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn Function(node: Key<'id, Function>) -> Self {
        Self::new(ExportDefaultDeclarationKind::Function(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn Class(node: Key<'id, Class>) -> Self {
        Self::new(ExportDefaultDeclarationKind::Class(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsFunction(node: Key<'id, TsFunction>) -> Self {
        Self::new(ExportDefaultDeclarationKind::TsFunction(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsInterfaceDeclaration(node: Key<'id, TsInterfaceDeclaration>) -> Self {
        Self::new(ExportDefaultDeclarationKind::TsInterfaceDeclaration(
            node.raw,
        ))
    }
}
impl<'id> Key<'id, TsType> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsAnyKeyword(node: Key<'id, TsAnyKeyword>) -> Self {
        Self::new(TsType::TsAnyKeyword(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsUnknownKeyword(node: Key<'id, TsUnknownKeyword>) -> Self {
        Self::new(TsType::TsUnknownKeyword(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsNeverKeyword(node: Key<'id, TsNeverKeyword>) -> Self {
        Self::new(TsType::TsNeverKeyword(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsVoidKeyword(node: Key<'id, TsVoidKeyword>) -> Self {
        Self::new(TsType::TsVoidKeyword(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsNullKeyword(node: Key<'id, TsNullKeyword>) -> Self {
        Self::new(TsType::TsNullKeyword(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsUndefinedKeyword(node: Key<'id, TsUndefinedKeyword>) -> Self {
        Self::new(TsType::TsUndefinedKeyword(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsStringKeyword(node: Key<'id, TsStringKeyword>) -> Self {
        Self::new(TsType::TsStringKeyword(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsNumberKeyword(node: Key<'id, TsNumberKeyword>) -> Self {
        Self::new(TsType::TsNumberKeyword(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsBigIntKeyword(node: Key<'id, TsBigIntKeyword>) -> Self {
        Self::new(TsType::TsBigIntKeyword(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsBooleanKeyword(node: Key<'id, TsBooleanKeyword>) -> Self {
        Self::new(TsType::TsBooleanKeyword(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsSymbolKeyword(node: Key<'id, TsSymbolKeyword>) -> Self {
        Self::new(TsType::TsSymbolKeyword(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsObjectKeyword(node: Key<'id, TsObjectKeyword>) -> Self {
        Self::new(TsType::TsObjectKeyword(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsIntrinsicKeyword(node: Key<'id, TsIntrinsicKeyword>) -> Self {
        Self::new(TsType::TsIntrinsicKeyword(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsThisType(node: Key<'id, TsThisType>) -> Self {
        Self::new(TsType::TsThisType(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsTypeReference(node: Key<'id, TsTypeReference>) -> Self {
        Self::new(TsType::TsTypeReference(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsTypeQuery(node: Key<'id, TsTypeQuery>) -> Self {
        Self::new(TsType::TsTypeQuery(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsImportType(node: Key<'id, TsImportType>) -> Self {
        Self::new(TsType::TsImportType(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsLiteralType(node: Key<'id, TsLiteralType>) -> Self {
        Self::new(TsType::TsLiteralType(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsTemplateLiteralType(node: Key<'id, TsTemplateLiteralType>) -> Self {
        Self::new(TsType::TsTemplateLiteralType(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsArrayType(node: Key<'id, TsArrayType>) -> Self {
        Self::new(TsType::TsArrayType(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsIndexedAccessType(node: Key<'id, TsIndexedAccessType>) -> Self {
        Self::new(TsType::TsIndexedAccessType(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsTupleType(node: Key<'id, TsTupleType>) -> Self {
        Self::new(TsType::TsTupleType(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsOptionalType(node: Key<'id, TsOptionalType>) -> Self {
        Self::new(TsType::TsOptionalType(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsRestType(node: Key<'id, TsRestType>) -> Self {
        Self::new(TsType::TsRestType(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsJsDocNullableType(node: Key<'id, TsJsDocNullableType>) -> Self {
        Self::new(TsType::TsJsDocNullableType(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsJsDocNonNullableType(node: Key<'id, TsJsDocNonNullableType>) -> Self {
        Self::new(TsType::TsJsDocNonNullableType(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsJsDocUnknownType(node: Key<'id, TsJsDocUnknownType>) -> Self {
        Self::new(TsType::TsJsDocUnknownType(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsUnionType(node: Key<'id, TsUnionType>) -> Self {
        Self::new(TsType::TsUnionType(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsIntersectionType(node: Key<'id, TsIntersectionType>) -> Self {
        Self::new(TsType::TsIntersectionType(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsConditionalType(node: Key<'id, TsConditionalType>) -> Self {
        Self::new(TsType::TsConditionalType(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsInferType(node: Key<'id, TsInferType>) -> Self {
        Self::new(TsType::TsInferType(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsTypeOperator(node: Key<'id, TsTypeOperator>) -> Self {
        Self::new(TsType::TsTypeOperator(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsParenthesizedType(node: Key<'id, TsParenthesizedType>) -> Self {
        Self::new(TsType::TsParenthesizedType(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsFunctionType(node: Key<'id, TsFunctionType>) -> Self {
        Self::new(TsType::TsFunctionType(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsConstructorType(node: Key<'id, TsConstructorType>) -> Self {
        Self::new(TsType::TsConstructorType(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsTypePredicate(node: Key<'id, TsTypePredicate>) -> Self {
        Self::new(TsType::TsTypePredicate(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsTypeLiteral(node: Key<'id, TsTypeLiteral>) -> Self {
        Self::new(TsType::TsTypeLiteral(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsMappedType(node: Key<'id, TsMappedType>) -> Self {
        Self::new(TsType::TsMappedType(node.raw))
    }
}
impl<'id> Key<'id, TsTypeName> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn IdentifierReference(node: Key<'id, IdentifierReference>) -> Self {
        Self::new(TsTypeName::IdentifierReference(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsQualifiedName(node: Key<'id, TsQualifiedName>) -> Self {
        Self::new(TsTypeName::TsQualifiedName(node.raw))
    }
}
impl<'id> Key<'id, TsQualifiedNameLeft> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn IdentifierReference(node: Key<'id, IdentifierReference>) -> Self {
        Self::new(TsQualifiedNameLeft::IdentifierReference(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn IdentifierName(node: Key<'id, IdentifierName>) -> Self {
        Self::new(TsQualifiedNameLeft::IdentifierName(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn BindingIdentifier(node: Key<'id, BindingIdentifier>) -> Self {
        Self::new(TsQualifiedNameLeft::BindingIdentifier(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ThisExpression(node: Key<'id, ThisExpression>) -> Self {
        Self::new(TsQualifiedNameLeft::ThisExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsQualifiedName(node: Key<'id, TsQualifiedName>) -> Self {
        Self::new(TsQualifiedNameLeft::TsQualifiedName(node.raw))
    }
}
impl<'id> Key<'id, TsImportTypeQualifier> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn IdentifierName(node: Key<'id, IdentifierName>) -> Self {
        Self::new(TsImportTypeQualifier::IdentifierName(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsQualifiedName(node: Key<'id, TsQualifiedName>) -> Self {
        Self::new(TsImportTypeQualifier::TsQualifiedName(node.raw))
    }
}
impl<'id> Key<'id, TsTypeQueryExprName> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsTypeName(node: Key<'id, TsTypeName>) -> Self {
        Self::new(TsTypeQueryExprName::TsTypeName(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn ThisExpression(node: Key<'id, ThisExpression>) -> Self {
        Self::new(TsTypeQueryExprName::ThisExpression(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsImportType(node: Key<'id, TsImportType>) -> Self {
        Self::new(TsTypeQueryExprName::TsImportType(node.raw))
    }
}
impl<'id> Key<'id, TsLiteral> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn StringLiteral(node: Key<'id, StringLiteral>) -> Self {
        Self::new(TsLiteral::StringLiteral(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn NumericLiteral(node: Key<'id, NumericLiteral>) -> Self {
        Self::new(TsLiteral::NumericLiteral(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn BigIntLiteral(node: Key<'id, BigIntLiteral>) -> Self {
        Self::new(TsLiteral::BigIntLiteral(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn BooleanLiteral(node: Key<'id, BooleanLiteral>) -> Self {
        Self::new(TsLiteral::BooleanLiteral(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TemplateLiteral(node: Key<'id, TemplateLiteral>) -> Self {
        Self::new(TsLiteral::TemplateLiteral(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn UnaryExpression(node: Key<'id, UnaryExpression>) -> Self {
        Self::new(TsLiteral::UnaryExpression(node.raw))
    }
}
impl<'id> Key<'id, TsTupleElement> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsType(node: Key<'id, TsType>) -> Self {
        Self::new(TsTupleElement::TsType(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsNamedTupleMember(node: Key<'id, TsNamedTupleMember>) -> Self {
        Self::new(TsTupleElement::TsNamedTupleMember(node.raw))
    }
}
impl<'id> Key<'id, TsTypeElement> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsPropertySignature(node: Key<'id, TsPropertySignature>) -> Self {
        Self::new(TsTypeElement::TsPropertySignature(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsMethodSignature(node: Key<'id, TsMethodSignature>) -> Self {
        Self::new(TsTypeElement::TsMethodSignature(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsCallSignatureDeclaration(node: Key<'id, TsCallSignatureDeclaration>) -> Self {
        Self::new(TsTypeElement::TsCallSignatureDeclaration(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsConstructSignatureDeclaration(
        node: Key<'id, TsConstructSignatureDeclaration>,
    ) -> Self {
        Self::new(TsTypeElement::TsConstructSignatureDeclaration(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsIndexSignature(node: Key<'id, TsIndexSignature>) -> Self {
        Self::new(TsTypeElement::TsIndexSignature(node.raw))
    }
}
impl<'id> Key<'id, TsTypePredicateName> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn IdentifierName(node: Key<'id, IdentifierName>) -> Self {
        Self::new(TsTypePredicateName::IdentifierName(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsThisType(node: Key<'id, TsThisType>) -> Self {
        Self::new(TsTypePredicateName::TsThisType(node.raw))
    }
}
impl<'id> Key<'id, TsEnumMemberName> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn IdentifierName(node: Key<'id, IdentifierName>) -> Self {
        Self::new(TsEnumMemberName::IdentifierName(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn StringLiteral(node: Key<'id, StringLiteral>) -> Self {
        Self::new(TsEnumMemberName::StringLiteral(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TemplateLiteral(node: Key<'id, TemplateLiteral>) -> Self {
        Self::new(TsEnumMemberName::TemplateLiteral(node.raw))
    }
}
impl<'id> Key<'id, TsModuleName> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn BindingIdentifier(node: Key<'id, BindingIdentifier>) -> Self {
        Self::new(TsModuleName::BindingIdentifier(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn StringLiteral(node: Key<'id, StringLiteral>) -> Self {
        Self::new(TsModuleName::StringLiteral(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsQualifiedName(node: Key<'id, TsQualifiedName>) -> Self {
        Self::new(TsModuleName::TsQualifiedName(node.raw))
    }
}
impl<'id> Key<'id, TsModuleBody> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsModuleBlock(node: Key<'id, TsModuleBlock>) -> Self {
        Self::new(TsModuleBody::TsModuleBlock(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsModuleDeclaration(node: Key<'id, TsModuleDeclaration>) -> Self {
        Self::new(TsModuleBody::TsModuleDeclaration(node.raw))
    }
}
impl<'id> Key<'id, TsModuleReference> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsTypeName(node: Key<'id, TsTypeName>) -> Self {
        Self::new(TsModuleReference::TsTypeName(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn TsExternalModuleReference(node: Key<'id, TsExternalModuleReference>) -> Self {
        Self::new(TsModuleReference::TsExternalModuleReference(node.raw))
    }
}
impl<'id> Key<'id, JsxElementName> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn JsxIdentifier(node: Key<'id, JsxIdentifier>) -> Self {
        Self::new(JsxElementName::JsxIdentifier(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn JsxNamespacedName(node: Key<'id, JsxNamespacedName>) -> Self {
        Self::new(JsxElementName::JsxNamespacedName(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn JsxMemberExpression(node: Key<'id, JsxMemberExpression>) -> Self {
        Self::new(JsxElementName::JsxMemberExpression(node.raw))
    }
}
impl<'id> Key<'id, JsxMemberExpressionObject> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn JsxIdentifier(node: Key<'id, JsxIdentifier>) -> Self {
        Self::new(JsxMemberExpressionObject::JsxIdentifier(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn JsxMemberExpression(node: Key<'id, JsxMemberExpression>) -> Self {
        Self::new(JsxMemberExpressionObject::JsxMemberExpression(node.raw))
    }
}
impl<'id> Key<'id, JsxAttributeName> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn JsxIdentifier(node: Key<'id, JsxIdentifier>) -> Self {
        Self::new(JsxAttributeName::JsxIdentifier(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn JsxNamespacedName(node: Key<'id, JsxNamespacedName>) -> Self {
        Self::new(JsxAttributeName::JsxNamespacedName(node.raw))
    }
}
impl<'id> Key<'id, JsxAttributeItem> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn JsxAttribute(node: Key<'id, JsxAttribute>) -> Self {
        Self::new(JsxAttributeItem::JsxAttribute(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn JsxSpreadAttribute(node: Key<'id, JsxSpreadAttribute>) -> Self {
        Self::new(JsxAttributeItem::JsxSpreadAttribute(node.raw))
    }
}
impl<'id> Key<'id, JsxAttributeValue> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn StringLiteral(node: Key<'id, StringLiteral>) -> Self {
        Self::new(JsxAttributeValue::StringLiteral(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn JsxExpressionContainer(node: Key<'id, JsxExpressionContainer>) -> Self {
        Self::new(JsxAttributeValue::JsxExpressionContainer(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn JsxElement(node: Key<'id, JsxElement>) -> Self {
        Self::new(JsxAttributeValue::JsxElement(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn JsxFragment(node: Key<'id, JsxFragment>) -> Self {
        Self::new(JsxAttributeValue::JsxFragment(node.raw))
    }
}
impl<'id> Key<'id, JsxExpression> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn Expr(node: Key<'id, Expr>) -> Self {
        Self::new(JsxExpression::Expr(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn JsxEmptyExpression(node: Key<'id, JsxEmptyExpression>) -> Self {
        Self::new(JsxExpression::JsxEmptyExpression(node.raw))
    }
}
impl<'id> Key<'id, JsxChild> {
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn JsxText(node: Key<'id, JsxText>) -> Self {
        Self::new(JsxChild::JsxText(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn JsxExpressionContainer(node: Key<'id, JsxExpressionContainer>) -> Self {
        Self::new(JsxChild::JsxExpressionContainer(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn JsxSpreadChild(node: Key<'id, JsxSpreadChild>) -> Self {
        Self::new(JsxChild::JsxSpreadChild(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn JsxElement(node: Key<'id, JsxElement>) -> Self {
        Self::new(JsxChild::JsxElement(node.raw))
    }
    #[allow(non_snake_case)]
    #[inline(always)]
    pub fn JsxFragment(node: Key<'id, JsxFragment>) -> Self {
        Self::new(JsxChild::JsxFragment(node.raw))
    }
}
impl<'a, 'id> Ast<'a, 'id> {
    /// Returns the branded typed wrapper for the concrete node stored at `node_id`.
    #[inline(always)]
    pub fn kind_data(&self, node_id: Key<'id, NodeId>) -> NodeKindData<'id> {
        let kind = self.node_kind(node_id);
        unsafe { std::mem::transmute(AstEnumDataRepr { kind, node_id }) }
    }
    #[inline(always)]
    pub fn stmt_data(&self, node: Key<'id, Stmt>) -> StmtData<'id> {
        match self.inner.stmt_data(node.raw) {
            crate::StmtData::BlockStatement(v) => StmtData::BlockStatement(Key::new(v)),
            crate::StmtData::BreakStatement(v) => StmtData::BreakStatement(Key::new(v)),
            crate::StmtData::ContinueStatement(v) => StmtData::ContinueStatement(Key::new(v)),
            crate::StmtData::DebuggerStatement(v) => StmtData::DebuggerStatement(Key::new(v)),
            crate::StmtData::DoWhileStatement(v) => StmtData::DoWhileStatement(Key::new(v)),
            crate::StmtData::EmptyStatement(v) => StmtData::EmptyStatement(Key::new(v)),
            crate::StmtData::ExpressionStatement(v) => StmtData::ExpressionStatement(Key::new(v)),
            crate::StmtData::ForInStatement(v) => StmtData::ForInStatement(Key::new(v)),
            crate::StmtData::ForOfStatement(v) => StmtData::ForOfStatement(Key::new(v)),
            crate::StmtData::ForStatement(v) => StmtData::ForStatement(Key::new(v)),
            crate::StmtData::IfStatement(v) => StmtData::IfStatement(Key::new(v)),
            crate::StmtData::LabeledStatement(v) => StmtData::LabeledStatement(Key::new(v)),
            crate::StmtData::ReturnStatement(v) => StmtData::ReturnStatement(Key::new(v)),
            crate::StmtData::SwitchStatement(v) => StmtData::SwitchStatement(Key::new(v)),
            crate::StmtData::ThrowStatement(v) => StmtData::ThrowStatement(Key::new(v)),
            crate::StmtData::TryStatement(v) => StmtData::TryStatement(Key::new(v)),
            crate::StmtData::WhileStatement(v) => StmtData::WhileStatement(Key::new(v)),
            crate::StmtData::WithStatement(v) => StmtData::WithStatement(Key::new(v)),
            crate::StmtData::Declaration(v) => StmtData::Declaration(Key::new(v)),
            crate::StmtData::ImportDeclaration(v) => StmtData::ImportDeclaration(Key::new(v)),
            crate::StmtData::ExportNamedDeclaration(v) => {
                StmtData::ExportNamedDeclaration(Key::new(v))
            }
            crate::StmtData::ExportDefaultDeclaration(v) => {
                StmtData::ExportDefaultDeclaration(Key::new(v))
            }
            crate::StmtData::ExportAllDeclaration(v) => StmtData::ExportAllDeclaration(Key::new(v)),
            crate::StmtData::TsExportAssignment(v) => StmtData::TsExportAssignment(Key::new(v)),
            crate::StmtData::TsNamespaceExportDeclaration(v) => {
                StmtData::TsNamespaceExportDeclaration(Key::new(v))
            }
        }
    }
    #[inline(always)]
    pub fn decl_data(&self, node: Key<'id, Decl>) -> DeclData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_decl());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn expr_data(&self, node: Key<'id, Expr>) -> ExprData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_expr());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn binding_pattern_data(&self, node: Key<'id, BindingPattern>) -> BindingPatternData<'id> {
        match self.inner.binding_pattern_data(node.raw) {
            crate::BindingPatternData::BindingIdentifier(v) => {
                BindingPatternData::BindingIdentifier(Key::new(v))
            }
            crate::BindingPatternData::SimpleAssignmentTarget(v) => {
                BindingPatternData::SimpleAssignmentTarget(Key::new(v))
            }
            crate::BindingPatternData::AssignmentPattern(v) => {
                BindingPatternData::AssignmentPattern(Key::new(v))
            }
            crate::BindingPatternData::BindingRestElement(v) => {
                BindingPatternData::BindingRestElement(Key::new(v))
            }
            crate::BindingPatternData::ArrayPattern(v) => {
                BindingPatternData::ArrayPattern(Key::new(v))
            }
            crate::BindingPatternData::ObjectPattern(v) => {
                BindingPatternData::ObjectPattern(Key::new(v))
            }
        }
    }
    #[inline(always)]
    pub fn assignment_target_data(
        &self,
        node: Key<'id, AssignmentTarget>,
    ) -> AssignmentTargetData<'id> {
        match self.inner.assignment_target_data(node.raw) {
            crate::AssignmentTargetData::SimpleAssignmentTarget(v) => {
                AssignmentTargetData::SimpleAssignmentTarget(Key::new(v))
            }
            crate::AssignmentTargetData::ArrayAssignmentTarget(v) => {
                AssignmentTargetData::ArrayAssignmentTarget(Key::new(v))
            }
            crate::AssignmentTargetData::ObjectAssignmentTarget(v) => {
                AssignmentTargetData::ObjectAssignmentTarget(Key::new(v))
            }
        }
    }
    #[inline(always)]
    pub fn simple_assignment_target_data(
        &self,
        node: Key<'id, SimpleAssignmentTarget>,
    ) -> SimpleAssignmentTargetData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_simple_assignment_target());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn property_key_data(&self, node: Key<'id, PropertyKey>) -> PropertyKeyData<'id> {
        match self.inner.property_key_data(node.raw) {
            crate::PropertyKeyData::IdentifierName(v) => {
                PropertyKeyData::IdentifierName(Key::new(v))
            }
            crate::PropertyKeyData::Expr(v) => PropertyKeyData::Expr(Key::new(v)),
        }
    }
    #[inline(always)]
    pub fn module_export_name_data(
        &self,
        node: Key<'id, ModuleExportName>,
    ) -> ModuleExportNameData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_module_export_name());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn argument_data(&self, node: Key<'id, Argument>) -> ArgumentData<'id> {
        match self.inner.argument_data(node.raw) {
            crate::ArgumentData::Expr(v) => ArgumentData::Expr(Key::new(v)),
            crate::ArgumentData::SpreadElement(v) => ArgumentData::SpreadElement(Key::new(v)),
        }
    }
    #[inline(always)]
    pub fn object_property_kind_data(
        &self,
        node: Key<'id, ObjectPropertyKind>,
    ) -> ObjectPropertyKindData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_object_property_kind());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn for_statement_init_data(
        &self,
        node: Key<'id, ForStatementInit>,
    ) -> ForStatementInitData<'id> {
        match self.inner.for_statement_init_data(node.raw) {
            crate::ForStatementInitData::VariableDeclaration(v) => {
                ForStatementInitData::VariableDeclaration(Key::new(v))
            }
            crate::ForStatementInitData::Expr(v) => ForStatementInitData::Expr(Key::new(v)),
        }
    }
    #[inline(always)]
    pub fn for_statement_left_data(
        &self,
        node: Key<'id, ForStatementLeft>,
    ) -> ForStatementLeftData<'id> {
        match self.inner.for_statement_left_data(node.raw) {
            crate::ForStatementLeftData::VariableDeclaration(v) => {
                ForStatementLeftData::VariableDeclaration(Key::new(v))
            }
            crate::ForStatementLeftData::AssignmentTarget(v) => {
                ForStatementLeftData::AssignmentTarget(Key::new(v))
            }
        }
    }
    #[inline(always)]
    pub fn arrow_function_body_data(
        &self,
        node: Key<'id, ArrowFunctionBody>,
    ) -> ArrowFunctionBodyData<'id> {
        match self.inner.arrow_function_body_data(node.raw) {
            crate::ArrowFunctionBodyData::FunctionBody(v) => {
                ArrowFunctionBodyData::FunctionBody(Key::new(v))
            }
            crate::ArrowFunctionBodyData::Expr(v) => ArrowFunctionBodyData::Expr(Key::new(v)),
        }
    }
    #[inline(always)]
    pub fn formal_parameter_item_data(
        &self,
        node: Key<'id, FormalParameterItem>,
    ) -> FormalParameterItemData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_formal_parameter_item());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn formal_parameter_pattern_data(
        &self,
        node: Key<'id, FormalParameterPattern>,
    ) -> FormalParameterPatternData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_formal_parameter_pattern());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn class_element_data(&self, node: Key<'id, ClassElement>) -> ClassElementData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_class_element());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn import_declaration_specifier_data(
        &self,
        node: Key<'id, ImportDeclarationSpecifier>,
    ) -> ImportDeclarationSpecifierData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_import_declaration_specifier());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn export_default_declaration_kind_data(
        &self,
        node: Key<'id, ExportDefaultDeclarationKind>,
    ) -> ExportDefaultDeclarationKindData<'id> {
        match self.inner.export_default_declaration_kind_data(node.raw) {
            crate::ExportDefaultDeclarationKindData::Expr(v) => {
                ExportDefaultDeclarationKindData::Expr(Key::new(v))
            }
            crate::ExportDefaultDeclarationKindData::Function(v) => {
                ExportDefaultDeclarationKindData::Function(Key::new(v))
            }
            crate::ExportDefaultDeclarationKindData::Class(v) => {
                ExportDefaultDeclarationKindData::Class(Key::new(v))
            }
            crate::ExportDefaultDeclarationKindData::TsFunction(v) => {
                ExportDefaultDeclarationKindData::TsFunction(Key::new(v))
            }
            crate::ExportDefaultDeclarationKindData::TsInterfaceDeclaration(v) => {
                ExportDefaultDeclarationKindData::TsInterfaceDeclaration(Key::new(v))
            }
        }
    }
    #[inline(always)]
    pub fn ts_type_data(&self, node: Key<'id, TsType>) -> TsTypeData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_ts_type());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn ts_type_name_data(&self, node: Key<'id, TsTypeName>) -> TsTypeNameData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_ts_type_name());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn ts_qualified_name_left_data(
        &self,
        node: Key<'id, TsQualifiedNameLeft>,
    ) -> TsQualifiedNameLeftData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_ts_qualified_name_left());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn ts_import_type_qualifier_data(
        &self,
        node: Key<'id, TsImportTypeQualifier>,
    ) -> TsImportTypeQualifierData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_ts_import_type_qualifier());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn ts_type_query_expr_name_data(
        &self,
        node: Key<'id, TsTypeQueryExprName>,
    ) -> TsTypeQueryExprNameData<'id> {
        match self.inner.ts_type_query_expr_name_data(node.raw) {
            crate::TsTypeQueryExprNameData::TsTypeName(v) => {
                TsTypeQueryExprNameData::TsTypeName(Key::new(v))
            }
            crate::TsTypeQueryExprNameData::ThisExpression(v) => {
                TsTypeQueryExprNameData::ThisExpression(Key::new(v))
            }
            crate::TsTypeQueryExprNameData::TsImportType(v) => {
                TsTypeQueryExprNameData::TsImportType(Key::new(v))
            }
        }
    }
    #[inline(always)]
    pub fn ts_literal_data(&self, node: Key<'id, TsLiteral>) -> TsLiteralData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_ts_literal());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn ts_tuple_element_data(&self, node: Key<'id, TsTupleElement>) -> TsTupleElementData<'id> {
        match self.inner.ts_tuple_element_data(node.raw) {
            crate::TsTupleElementData::TsType(v) => TsTupleElementData::TsType(Key::new(v)),
            crate::TsTupleElementData::TsNamedTupleMember(v) => {
                TsTupleElementData::TsNamedTupleMember(Key::new(v))
            }
        }
    }
    #[inline(always)]
    pub fn ts_type_element_data(&self, node: Key<'id, TsTypeElement>) -> TsTypeElementData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_ts_type_element());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn ts_type_predicate_name_data(
        &self,
        node: Key<'id, TsTypePredicateName>,
    ) -> TsTypePredicateNameData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_ts_type_predicate_name());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn ts_enum_member_name_data(
        &self,
        node: Key<'id, TsEnumMemberName>,
    ) -> TsEnumMemberNameData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_ts_enum_member_name());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn ts_module_name_data(&self, node: Key<'id, TsModuleName>) -> TsModuleNameData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_ts_module_name());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn ts_module_body_data(&self, node: Key<'id, TsModuleBody>) -> TsModuleBodyData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_ts_module_body());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn ts_module_reference_data(
        &self,
        node: Key<'id, TsModuleReference>,
    ) -> TsModuleReferenceData<'id> {
        match self.inner.ts_module_reference_data(node.raw) {
            crate::TsModuleReferenceData::TsTypeName(v) => {
                TsModuleReferenceData::TsTypeName(Key::new(v))
            }
            crate::TsModuleReferenceData::TsExternalModuleReference(v) => {
                TsModuleReferenceData::TsExternalModuleReference(Key::new(v))
            }
        }
    }
    #[inline(always)]
    pub fn jsx_element_name_data(&self, node: Key<'id, JsxElementName>) -> JsxElementNameData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_jsx_element_name());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn jsx_member_expression_object_data(
        &self,
        node: Key<'id, JsxMemberExpressionObject>,
    ) -> JsxMemberExpressionObjectData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_jsx_member_expression_object());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn jsx_attribute_name_data(
        &self,
        node: Key<'id, JsxAttributeName>,
    ) -> JsxAttributeNameData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_jsx_attribute_name());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn jsx_attribute_item_data(
        &self,
        node: Key<'id, JsxAttributeItem>,
    ) -> JsxAttributeItemData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_jsx_attribute_item());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn jsx_attribute_value_data(
        &self,
        node: Key<'id, JsxAttributeValue>,
    ) -> JsxAttributeValueData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_jsx_attribute_value());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
    #[inline(always)]
    pub fn jsx_expression_data(&self, node: Key<'id, JsxExpression>) -> JsxExpressionData<'id> {
        match self.inner.jsx_expression_data(node.raw) {
            crate::JsxExpressionData::Expr(v) => JsxExpressionData::Expr(Key::new(v)),
            crate::JsxExpressionData::JsxEmptyExpression(v) => {
                JsxExpressionData::JsxEmptyExpression(Key::new(v))
            }
        }
    }
    #[inline(always)]
    pub fn jsx_child_data(&self, node: Key<'id, JsxChild>) -> JsxChildData<'id> {
        let kind = self.node_kind(node.node_id());
        debug_assert!(kind.is_jsx_child());
        unsafe {
            std::mem::transmute(AstEnumDataRepr {
                kind,
                node_id: node.node_id(),
            })
        }
    }
}
