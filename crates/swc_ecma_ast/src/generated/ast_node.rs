#![allow(unused)]
use crate::handle::sealed::AstNode as SealedAstNode;
use crate::{Ast, GetSpan, SetSpan, ast::*, brand::Brand, handle::*};
/// The concrete type stored at a node ID.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    Program,
    Super,
    ThisExpression,
    StringLiteral,
    NumericLiteral,
    BigIntLiteral,
    BooleanLiteral,
    NullLiteral,
    RegExpLiteral,
    TemplateLiteral,
    TemplateElement,
    IdentifierReference,
    PrivateIdentifier,
    BindingIdentifier,
    IdentifierName,
    LabelIdentifier,
    AssignmentPattern,
    BindingRestElement,
    ArrayPattern,
    ObjectPattern,
    BindingProperty,
    BinaryExpression,
    LogicalExpression,
    ConditionalExpression,
    UnaryExpression,
    UpdateExpression,
    AssignmentExpression,
    VariableDeclaration,
    VariableDeclarator,
    IfStatement,
    SwitchStatement,
    SwitchCase,
    ForStatement,
    ForInStatement,
    ForOfStatement,
    TryStatement,
    CatchClause,
    BreakStatement,
    ContinueStatement,
    LabeledStatement,
    ExpressionStatement,
    ReturnStatement,
    ThrowStatement,
    DebuggerStatement,
    EmptyStatement,
    Directive,
    Decorator,
    Class,
    ClassBody,
    MethodDefinition,
    PropertyDefinition,
    StaticBlock,
    Function,
    FunctionBody,
    BlockStatement,
    WhileStatement,
    DoWhileStatement,
    WithStatement,
    FormalParameters,
    FormalParameter,
    FormalParameterRest,
    ArrayExpression,
    ObjectExpression,
    SpreadElement,
    ObjectProperty,
    ParenthesizedExpression,
    ArrowFunctionExpression,
    SequenceExpression,
    MemberExpression,
    CallExpression,
    ChainExpression,
    TaggedTemplateExpression,
    NewExpression,
    AwaitExpression,
    YieldExpression,
    MetaProperty,
    ImportExpression,
    ImportDeclaration,
    ImportSpecifier,
    ImportDefaultSpecifier,
    ImportNamespaceSpecifier,
    ImportAttribute,
    ExportNamedDeclaration,
    ExportDefaultDeclaration,
    ExportAllDeclaration,
    ExportSpecifier,
    Hashbang,
    TsFunction,
    TsMethodDefinition,
    TsTypeAnnotation,
    TsAnyKeyword,
    TsUnknownKeyword,
    TsNeverKeyword,
    TsVoidKeyword,
    TsNullKeyword,
    TsUndefinedKeyword,
    TsStringKeyword,
    TsNumberKeyword,
    TsBigIntKeyword,
    TsBooleanKeyword,
    TsSymbolKeyword,
    TsObjectKeyword,
    TsIntrinsicKeyword,
    TsThisType,
    TsTypeReference,
    TsQualifiedName,
    TsTypeQuery,
    TsImportType,
    TsTypeParameter,
    TsTypeParameterDeclaration,
    TsTypeParameterInstantiation,
    TsLiteralType,
    TsTemplateLiteralType,
    TsArrayType,
    TsIndexedAccessType,
    TsTupleType,
    TsNamedTupleMember,
    TsOptionalType,
    TsRestType,
    TsJsDocNullableType,
    TsJsDocNonNullableType,
    TsJsDocUnknownType,
    TsUnionType,
    TsIntersectionType,
    TsConditionalType,
    TsInferType,
    TsTypeOperator,
    TsParenthesizedType,
    TsFunctionType,
    TsConstructorType,
    TsTypePredicate,
    TsTypeLiteral,
    TsMappedType,
    TsPropertySignature,
    TsMethodSignature,
    TsCallSignatureDeclaration,
    TsConstructSignatureDeclaration,
    TsIndexSignature,
    TsTypeAliasDeclaration,
    TsInterfaceDeclaration,
    TsInterfaceBody,
    TsInterfaceHeritage,
    TsClassImplements,
    TsEnumDeclaration,
    TsEnumBody,
    TsEnumMember,
    TsModuleDeclaration,
    TsModuleBlock,
    TsGlobalDeclaration,
    TsParameterProperty,
    TsThisParameter,
    TsAsExpression,
    TsSatisfiesExpression,
    TsTypeAssertion,
    TsNonNullExpression,
    TsInstantiationExpression,
    TsExportAssignment,
    TsNamespaceExportDeclaration,
    TsImportEqualsDeclaration,
    TsExternalModuleReference,
    TsIndexSignatureParameter,
    JsxElement,
    JsxOpeningElement,
    JsxClosingElement,
    JsxFragment,
    JsxOpeningFragment,
    JsxClosingFragment,
    JsxIdentifier,
    JsxNamespacedName,
    JsxMemberExpression,
    JsxAttribute,
    JsxSpreadAttribute,
    JsxExpressionContainer,
    JsxEmptyExpression,
    JsxText,
    JsxSpreadChild,
}
impl NodeKind {
    pub const COUNT: u8 = 176u8;
    #[inline]
    pub const fn is_stmt(self) -> bool {
        matches!(
            self,
            Self::BlockStatement
                | Self::BreakStatement
                | Self::ContinueStatement
                | Self::DebuggerStatement
                | Self::DoWhileStatement
                | Self::EmptyStatement
                | Self::ExpressionStatement
                | Self::ForInStatement
                | Self::ForOfStatement
                | Self::ForStatement
                | Self::IfStatement
                | Self::LabeledStatement
                | Self::ReturnStatement
                | Self::SwitchStatement
                | Self::ThrowStatement
                | Self::TryStatement
                | Self::WhileStatement
                | Self::WithStatement
                | Self::VariableDeclaration
                | Self::Function
                | Self::Class
                | Self::TsFunction
                | Self::TsTypeAliasDeclaration
                | Self::TsInterfaceDeclaration
                | Self::TsEnumDeclaration
                | Self::TsModuleDeclaration
                | Self::TsGlobalDeclaration
                | Self::TsImportEqualsDeclaration
                | Self::ImportDeclaration
                | Self::ExportNamedDeclaration
                | Self::ExportDefaultDeclaration
                | Self::ExportAllDeclaration
                | Self::TsExportAssignment
                | Self::TsNamespaceExportDeclaration
        )
    }
    #[inline]
    pub const fn is_decl(self) -> bool {
        matches!(
            self,
            Self::VariableDeclaration
                | Self::Function
                | Self::Class
                | Self::TsFunction
                | Self::TsTypeAliasDeclaration
                | Self::TsInterfaceDeclaration
                | Self::TsEnumDeclaration
                | Self::TsModuleDeclaration
                | Self::TsGlobalDeclaration
                | Self::TsImportEqualsDeclaration
        )
    }
    #[inline]
    pub const fn is_expr(self) -> bool {
        matches!(
            self,
            Self::IdentifierReference
                | Self::ThisExpression
                | Self::Super
                | Self::MetaProperty
                | Self::StringLiteral
                | Self::NumericLiteral
                | Self::BigIntLiteral
                | Self::BooleanLiteral
                | Self::NullLiteral
                | Self::RegExpLiteral
                | Self::TemplateLiteral
                | Self::BinaryExpression
                | Self::LogicalExpression
                | Self::UnaryExpression
                | Self::UpdateExpression
                | Self::AssignmentExpression
                | Self::ConditionalExpression
                | Self::SequenceExpression
                | Self::MemberExpression
                | Self::CallExpression
                | Self::ChainExpression
                | Self::NewExpression
                | Self::TaggedTemplateExpression
                | Self::ArrowFunctionExpression
                | Self::ArrayExpression
                | Self::ObjectExpression
                | Self::ParenthesizedExpression
                | Self::Function
                | Self::Class
                | Self::ImportExpression
                | Self::AwaitExpression
                | Self::YieldExpression
                | Self::PrivateIdentifier
                | Self::TsAsExpression
                | Self::TsSatisfiesExpression
                | Self::TsTypeAssertion
                | Self::TsNonNullExpression
                | Self::TsInstantiationExpression
                | Self::JsxElement
                | Self::JsxFragment
        )
    }
    #[inline]
    pub const fn is_binding_pattern(self) -> bool {
        matches!(
            self,
            Self::BindingIdentifier
                | Self::IdentifierReference
                | Self::MemberExpression
                | Self::TsAsExpression
                | Self::TsSatisfiesExpression
                | Self::TsTypeAssertion
                | Self::TsNonNullExpression
                | Self::AssignmentPattern
                | Self::BindingRestElement
                | Self::ArrayPattern
                | Self::ObjectPattern
        )
    }
    #[inline]
    pub const fn is_assignment_target(self) -> bool {
        matches!(
            self,
            Self::IdentifierReference
                | Self::MemberExpression
                | Self::TsAsExpression
                | Self::TsSatisfiesExpression
                | Self::TsTypeAssertion
                | Self::TsNonNullExpression
                | Self::ArrayPattern
                | Self::ObjectPattern
        )
    }
    #[inline]
    pub const fn is_simple_assignment_target(self) -> bool {
        matches!(
            self,
            Self::IdentifierReference
                | Self::MemberExpression
                | Self::TsAsExpression
                | Self::TsSatisfiesExpression
                | Self::TsTypeAssertion
                | Self::TsNonNullExpression
        )
    }
    #[inline]
    pub const fn is_property_key(self) -> bool {
        matches!(
            self,
            Self::IdentifierName
                | Self::IdentifierReference
                | Self::ThisExpression
                | Self::Super
                | Self::MetaProperty
                | Self::StringLiteral
                | Self::NumericLiteral
                | Self::BigIntLiteral
                | Self::BooleanLiteral
                | Self::NullLiteral
                | Self::RegExpLiteral
                | Self::TemplateLiteral
                | Self::BinaryExpression
                | Self::LogicalExpression
                | Self::UnaryExpression
                | Self::UpdateExpression
                | Self::AssignmentExpression
                | Self::ConditionalExpression
                | Self::SequenceExpression
                | Self::MemberExpression
                | Self::CallExpression
                | Self::ChainExpression
                | Self::NewExpression
                | Self::TaggedTemplateExpression
                | Self::ArrowFunctionExpression
                | Self::ArrayExpression
                | Self::ObjectExpression
                | Self::ParenthesizedExpression
                | Self::Function
                | Self::Class
                | Self::ImportExpression
                | Self::AwaitExpression
                | Self::YieldExpression
                | Self::PrivateIdentifier
                | Self::TsAsExpression
                | Self::TsSatisfiesExpression
                | Self::TsTypeAssertion
                | Self::TsNonNullExpression
                | Self::TsInstantiationExpression
                | Self::JsxElement
                | Self::JsxFragment
        )
    }
    #[inline]
    pub const fn is_module_export_name(self) -> bool {
        matches!(self, Self::IdentifierName | Self::StringLiteral)
    }
    #[inline]
    pub const fn is_argument(self) -> bool {
        matches!(
            self,
            Self::IdentifierReference
                | Self::ThisExpression
                | Self::Super
                | Self::MetaProperty
                | Self::StringLiteral
                | Self::NumericLiteral
                | Self::BigIntLiteral
                | Self::BooleanLiteral
                | Self::NullLiteral
                | Self::RegExpLiteral
                | Self::TemplateLiteral
                | Self::BinaryExpression
                | Self::LogicalExpression
                | Self::UnaryExpression
                | Self::UpdateExpression
                | Self::AssignmentExpression
                | Self::ConditionalExpression
                | Self::SequenceExpression
                | Self::MemberExpression
                | Self::CallExpression
                | Self::ChainExpression
                | Self::NewExpression
                | Self::TaggedTemplateExpression
                | Self::ArrowFunctionExpression
                | Self::ArrayExpression
                | Self::ObjectExpression
                | Self::ParenthesizedExpression
                | Self::Function
                | Self::Class
                | Self::ImportExpression
                | Self::AwaitExpression
                | Self::YieldExpression
                | Self::PrivateIdentifier
                | Self::TsAsExpression
                | Self::TsSatisfiesExpression
                | Self::TsTypeAssertion
                | Self::TsNonNullExpression
                | Self::TsInstantiationExpression
                | Self::JsxElement
                | Self::JsxFragment
                | Self::SpreadElement
        )
    }
    #[inline]
    pub const fn is_object_property_kind(self) -> bool {
        matches!(self, Self::ObjectProperty | Self::SpreadElement)
    }
    #[inline]
    pub const fn is_for_statement_init(self) -> bool {
        matches!(
            self,
            Self::VariableDeclaration
                | Self::IdentifierReference
                | Self::ThisExpression
                | Self::Super
                | Self::MetaProperty
                | Self::StringLiteral
                | Self::NumericLiteral
                | Self::BigIntLiteral
                | Self::BooleanLiteral
                | Self::NullLiteral
                | Self::RegExpLiteral
                | Self::TemplateLiteral
                | Self::BinaryExpression
                | Self::LogicalExpression
                | Self::UnaryExpression
                | Self::UpdateExpression
                | Self::AssignmentExpression
                | Self::ConditionalExpression
                | Self::SequenceExpression
                | Self::MemberExpression
                | Self::CallExpression
                | Self::ChainExpression
                | Self::NewExpression
                | Self::TaggedTemplateExpression
                | Self::ArrowFunctionExpression
                | Self::ArrayExpression
                | Self::ObjectExpression
                | Self::ParenthesizedExpression
                | Self::Function
                | Self::Class
                | Self::ImportExpression
                | Self::AwaitExpression
                | Self::YieldExpression
                | Self::PrivateIdentifier
                | Self::TsAsExpression
                | Self::TsSatisfiesExpression
                | Self::TsTypeAssertion
                | Self::TsNonNullExpression
                | Self::TsInstantiationExpression
                | Self::JsxElement
                | Self::JsxFragment
        )
    }
    #[inline]
    pub const fn is_for_statement_left(self) -> bool {
        matches!(
            self,
            Self::VariableDeclaration
                | Self::IdentifierReference
                | Self::MemberExpression
                | Self::TsAsExpression
                | Self::TsSatisfiesExpression
                | Self::TsTypeAssertion
                | Self::TsNonNullExpression
                | Self::ArrayPattern
                | Self::ObjectPattern
        )
    }
    #[inline]
    pub const fn is_arrow_function_body(self) -> bool {
        matches!(
            self,
            Self::FunctionBody
                | Self::IdentifierReference
                | Self::ThisExpression
                | Self::Super
                | Self::MetaProperty
                | Self::StringLiteral
                | Self::NumericLiteral
                | Self::BigIntLiteral
                | Self::BooleanLiteral
                | Self::NullLiteral
                | Self::RegExpLiteral
                | Self::TemplateLiteral
                | Self::BinaryExpression
                | Self::LogicalExpression
                | Self::UnaryExpression
                | Self::UpdateExpression
                | Self::AssignmentExpression
                | Self::ConditionalExpression
                | Self::SequenceExpression
                | Self::MemberExpression
                | Self::CallExpression
                | Self::ChainExpression
                | Self::NewExpression
                | Self::TaggedTemplateExpression
                | Self::ArrowFunctionExpression
                | Self::ArrayExpression
                | Self::ObjectExpression
                | Self::ParenthesizedExpression
                | Self::Function
                | Self::Class
                | Self::ImportExpression
                | Self::AwaitExpression
                | Self::YieldExpression
                | Self::PrivateIdentifier
                | Self::TsAsExpression
                | Self::TsSatisfiesExpression
                | Self::TsTypeAssertion
                | Self::TsNonNullExpression
                | Self::TsInstantiationExpression
                | Self::JsxElement
                | Self::JsxFragment
        )
    }
    #[inline]
    pub const fn is_formal_parameter_item(self) -> bool {
        matches!(self, Self::FormalParameter | Self::TsParameterProperty)
    }
    #[inline]
    pub const fn is_formal_parameter_pattern(self) -> bool {
        matches!(
            self,
            Self::BindingIdentifier | Self::ArrayPattern | Self::ObjectPattern
        )
    }
    #[inline]
    pub const fn is_class_element(self) -> bool {
        matches!(
            self,
            Self::MethodDefinition
                | Self::PropertyDefinition
                | Self::StaticBlock
                | Self::TsMethodDefinition
                | Self::TsIndexSignature
        )
    }
    #[inline]
    pub const fn is_import_declaration_specifier(self) -> bool {
        matches!(
            self,
            Self::ImportSpecifier | Self::ImportDefaultSpecifier | Self::ImportNamespaceSpecifier
        )
    }
    #[inline]
    pub const fn is_export_default_declaration_kind(self) -> bool {
        matches!(
            self,
            Self::IdentifierReference
                | Self::ThisExpression
                | Self::Super
                | Self::MetaProperty
                | Self::StringLiteral
                | Self::NumericLiteral
                | Self::BigIntLiteral
                | Self::BooleanLiteral
                | Self::NullLiteral
                | Self::RegExpLiteral
                | Self::TemplateLiteral
                | Self::BinaryExpression
                | Self::LogicalExpression
                | Self::UnaryExpression
                | Self::UpdateExpression
                | Self::AssignmentExpression
                | Self::ConditionalExpression
                | Self::SequenceExpression
                | Self::MemberExpression
                | Self::CallExpression
                | Self::ChainExpression
                | Self::NewExpression
                | Self::TaggedTemplateExpression
                | Self::ArrowFunctionExpression
                | Self::ArrayExpression
                | Self::ObjectExpression
                | Self::ParenthesizedExpression
                | Self::Function
                | Self::Class
                | Self::ImportExpression
                | Self::AwaitExpression
                | Self::YieldExpression
                | Self::PrivateIdentifier
                | Self::TsAsExpression
                | Self::TsSatisfiesExpression
                | Self::TsTypeAssertion
                | Self::TsNonNullExpression
                | Self::TsInstantiationExpression
                | Self::JsxElement
                | Self::JsxFragment
                | Self::TsFunction
                | Self::TsInterfaceDeclaration
        )
    }
    #[inline]
    pub const fn is_ts_type(self) -> bool {
        matches!(
            self,
            Self::TsAnyKeyword
                | Self::TsUnknownKeyword
                | Self::TsNeverKeyword
                | Self::TsVoidKeyword
                | Self::TsNullKeyword
                | Self::TsUndefinedKeyword
                | Self::TsStringKeyword
                | Self::TsNumberKeyword
                | Self::TsBigIntKeyword
                | Self::TsBooleanKeyword
                | Self::TsSymbolKeyword
                | Self::TsObjectKeyword
                | Self::TsIntrinsicKeyword
                | Self::TsThisType
                | Self::TsTypeReference
                | Self::TsTypeQuery
                | Self::TsImportType
                | Self::TsLiteralType
                | Self::TsTemplateLiteralType
                | Self::TsArrayType
                | Self::TsIndexedAccessType
                | Self::TsTupleType
                | Self::TsOptionalType
                | Self::TsRestType
                | Self::TsJsDocNullableType
                | Self::TsJsDocNonNullableType
                | Self::TsJsDocUnknownType
                | Self::TsUnionType
                | Self::TsIntersectionType
                | Self::TsConditionalType
                | Self::TsInferType
                | Self::TsTypeOperator
                | Self::TsParenthesizedType
                | Self::TsFunctionType
                | Self::TsConstructorType
                | Self::TsTypePredicate
                | Self::TsTypeLiteral
                | Self::TsMappedType
        )
    }
    #[inline]
    pub const fn is_ts_type_name(self) -> bool {
        matches!(self, Self::IdentifierReference | Self::TsQualifiedName)
    }
    #[inline]
    pub const fn is_ts_qualified_name_left(self) -> bool {
        matches!(
            self,
            Self::IdentifierReference
                | Self::IdentifierName
                | Self::BindingIdentifier
                | Self::ThisExpression
                | Self::TsQualifiedName
        )
    }
    #[inline]
    pub const fn is_ts_import_type_qualifier(self) -> bool {
        matches!(self, Self::IdentifierName | Self::TsQualifiedName)
    }
    #[inline]
    pub const fn is_ts_type_query_expr_name(self) -> bool {
        matches!(
            self,
            Self::IdentifierReference
                | Self::TsQualifiedName
                | Self::ThisExpression
                | Self::TsImportType
        )
    }
    #[inline]
    pub const fn is_ts_literal(self) -> bool {
        matches!(
            self,
            Self::StringLiteral
                | Self::NumericLiteral
                | Self::BigIntLiteral
                | Self::BooleanLiteral
                | Self::TemplateLiteral
                | Self::UnaryExpression
        )
    }
    #[inline]
    pub const fn is_ts_tuple_element(self) -> bool {
        matches!(
            self,
            Self::TsAnyKeyword
                | Self::TsUnknownKeyword
                | Self::TsNeverKeyword
                | Self::TsVoidKeyword
                | Self::TsNullKeyword
                | Self::TsUndefinedKeyword
                | Self::TsStringKeyword
                | Self::TsNumberKeyword
                | Self::TsBigIntKeyword
                | Self::TsBooleanKeyword
                | Self::TsSymbolKeyword
                | Self::TsObjectKeyword
                | Self::TsIntrinsicKeyword
                | Self::TsThisType
                | Self::TsTypeReference
                | Self::TsTypeQuery
                | Self::TsImportType
                | Self::TsLiteralType
                | Self::TsTemplateLiteralType
                | Self::TsArrayType
                | Self::TsIndexedAccessType
                | Self::TsTupleType
                | Self::TsOptionalType
                | Self::TsRestType
                | Self::TsJsDocNullableType
                | Self::TsJsDocNonNullableType
                | Self::TsJsDocUnknownType
                | Self::TsUnionType
                | Self::TsIntersectionType
                | Self::TsConditionalType
                | Self::TsInferType
                | Self::TsTypeOperator
                | Self::TsParenthesizedType
                | Self::TsFunctionType
                | Self::TsConstructorType
                | Self::TsTypePredicate
                | Self::TsTypeLiteral
                | Self::TsMappedType
                | Self::TsNamedTupleMember
        )
    }
    #[inline]
    pub const fn is_ts_type_element(self) -> bool {
        matches!(
            self,
            Self::TsPropertySignature
                | Self::TsMethodSignature
                | Self::TsCallSignatureDeclaration
                | Self::TsConstructSignatureDeclaration
                | Self::TsIndexSignature
        )
    }
    #[inline]
    pub const fn is_ts_type_predicate_name(self) -> bool {
        matches!(self, Self::IdentifierName | Self::TsThisType)
    }
    #[inline]
    pub const fn is_ts_enum_member_name(self) -> bool {
        matches!(
            self,
            Self::IdentifierName | Self::StringLiteral | Self::TemplateLiteral
        )
    }
    #[inline]
    pub const fn is_ts_module_name(self) -> bool {
        matches!(
            self,
            Self::BindingIdentifier | Self::StringLiteral | Self::TsQualifiedName
        )
    }
    #[inline]
    pub const fn is_ts_module_body(self) -> bool {
        matches!(self, Self::TsModuleBlock | Self::TsModuleDeclaration)
    }
    #[inline]
    pub const fn is_ts_module_reference(self) -> bool {
        matches!(
            self,
            Self::IdentifierReference | Self::TsQualifiedName | Self::TsExternalModuleReference
        )
    }
    #[inline]
    pub const fn is_jsx_element_name(self) -> bool {
        matches!(
            self,
            Self::JsxIdentifier | Self::JsxNamespacedName | Self::JsxMemberExpression
        )
    }
    #[inline]
    pub const fn is_jsx_member_expression_object(self) -> bool {
        matches!(self, Self::JsxIdentifier | Self::JsxMemberExpression)
    }
    #[inline]
    pub const fn is_jsx_attribute_name(self) -> bool {
        matches!(self, Self::JsxIdentifier | Self::JsxNamespacedName)
    }
    #[inline]
    pub const fn is_jsx_attribute_item(self) -> bool {
        matches!(self, Self::JsxAttribute | Self::JsxSpreadAttribute)
    }
    #[inline]
    pub const fn is_jsx_attribute_value(self) -> bool {
        matches!(
            self,
            Self::StringLiteral
                | Self::JsxExpressionContainer
                | Self::JsxElement
                | Self::JsxFragment
        )
    }
    #[inline]
    pub const fn is_jsx_expression(self) -> bool {
        matches!(
            self,
            Self::IdentifierReference
                | Self::ThisExpression
                | Self::Super
                | Self::MetaProperty
                | Self::StringLiteral
                | Self::NumericLiteral
                | Self::BigIntLiteral
                | Self::BooleanLiteral
                | Self::NullLiteral
                | Self::RegExpLiteral
                | Self::TemplateLiteral
                | Self::BinaryExpression
                | Self::LogicalExpression
                | Self::UnaryExpression
                | Self::UpdateExpression
                | Self::AssignmentExpression
                | Self::ConditionalExpression
                | Self::SequenceExpression
                | Self::MemberExpression
                | Self::CallExpression
                | Self::ChainExpression
                | Self::NewExpression
                | Self::TaggedTemplateExpression
                | Self::ArrowFunctionExpression
                | Self::ArrayExpression
                | Self::ObjectExpression
                | Self::ParenthesizedExpression
                | Self::Function
                | Self::Class
                | Self::ImportExpression
                | Self::AwaitExpression
                | Self::YieldExpression
                | Self::PrivateIdentifier
                | Self::TsAsExpression
                | Self::TsSatisfiesExpression
                | Self::TsTypeAssertion
                | Self::TsNonNullExpression
                | Self::TsInstantiationExpression
                | Self::JsxElement
                | Self::JsxFragment
                | Self::JsxEmptyExpression
        )
    }
    #[inline]
    pub const fn is_jsx_child(self) -> bool {
        matches!(
            self,
            Self::JsxText
                | Self::JsxExpressionContainer
                | Self::JsxSpreadChild
                | Self::JsxElement
                | Self::JsxFragment
        )
    }
}
#[repr(C, u32)]
pub enum StmtData<B = Brand<'static>> {
    BlockStatement(BlockStatement<B>) = 1u32,
    BreakStatement(BreakStatement<B>) = 2u32,
    ContinueStatement(ContinueStatement<B>) = 3u32,
    DebuggerStatement(DebuggerStatement<B>) = 4u32,
    DoWhileStatement(DoWhileStatement<B>) = 5u32,
    EmptyStatement(EmptyStatement<B>) = 6u32,
    ExpressionStatement(ExpressionStatement<B>) = 7u32,
    ForInStatement(ForInStatement<B>) = 8u32,
    ForOfStatement(ForOfStatement<B>) = 9u32,
    ForStatement(ForStatement<B>) = 10u32,
    IfStatement(IfStatement<B>) = 11u32,
    LabeledStatement(LabeledStatement<B>) = 12u32,
    ReturnStatement(ReturnStatement<B>) = 13u32,
    SwitchStatement(SwitchStatement<B>) = 14u32,
    ThrowStatement(ThrowStatement<B>) = 15u32,
    TryStatement(TryStatement<B>) = 16u32,
    WhileStatement(WhileStatement<B>) = 17u32,
    WithStatement(WithStatement<B>) = 18u32,
    Declaration(Decl<B>) = 19u32,
    ImportDeclaration(ImportDeclaration<B>) = 20u32,
    ExportNamedDeclaration(ExportNamedDeclaration<B>) = 21u32,
    ExportDefaultDeclaration(ExportDefaultDeclaration<B>) = 22u32,
    ExportAllDeclaration(ExportAllDeclaration<B>) = 23u32,
    TsExportAssignment(TsExportAssignment<B>) = 24u32,
    TsNamespaceExportDeclaration(TsNamespaceExportDeclaration<B>) = 25u32,
}
impl<B> ::core::clone::Clone for StmtData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for StmtData<B> {}
impl<B> ::core::cmp::PartialEq for StmtData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::BlockStatement(v) => v.node_id(),
                Self::BreakStatement(v) => v.node_id(),
                Self::ContinueStatement(v) => v.node_id(),
                Self::DebuggerStatement(v) => v.node_id(),
                Self::DoWhileStatement(v) => v.node_id(),
                Self::EmptyStatement(v) => v.node_id(),
                Self::ExpressionStatement(v) => v.node_id(),
                Self::ForInStatement(v) => v.node_id(),
                Self::ForOfStatement(v) => v.node_id(),
                Self::ForStatement(v) => v.node_id(),
                Self::IfStatement(v) => v.node_id(),
                Self::LabeledStatement(v) => v.node_id(),
                Self::ReturnStatement(v) => v.node_id(),
                Self::SwitchStatement(v) => v.node_id(),
                Self::ThrowStatement(v) => v.node_id(),
                Self::TryStatement(v) => v.node_id(),
                Self::WhileStatement(v) => v.node_id(),
                Self::WithStatement(v) => v.node_id(),
                Self::Declaration(v) => v.node_id(),
                Self::ImportDeclaration(v) => v.node_id(),
                Self::ExportNamedDeclaration(v) => v.node_id(),
                Self::ExportDefaultDeclaration(v) => v.node_id(),
                Self::ExportAllDeclaration(v) => v.node_id(),
                Self::TsExportAssignment(v) => v.node_id(),
                Self::TsNamespaceExportDeclaration(v) => v.node_id(),
            } == match other {
                Self::BlockStatement(v) => v.node_id(),
                Self::BreakStatement(v) => v.node_id(),
                Self::ContinueStatement(v) => v.node_id(),
                Self::DebuggerStatement(v) => v.node_id(),
                Self::DoWhileStatement(v) => v.node_id(),
                Self::EmptyStatement(v) => v.node_id(),
                Self::ExpressionStatement(v) => v.node_id(),
                Self::ForInStatement(v) => v.node_id(),
                Self::ForOfStatement(v) => v.node_id(),
                Self::ForStatement(v) => v.node_id(),
                Self::IfStatement(v) => v.node_id(),
                Self::LabeledStatement(v) => v.node_id(),
                Self::ReturnStatement(v) => v.node_id(),
                Self::SwitchStatement(v) => v.node_id(),
                Self::ThrowStatement(v) => v.node_id(),
                Self::TryStatement(v) => v.node_id(),
                Self::WhileStatement(v) => v.node_id(),
                Self::WithStatement(v) => v.node_id(),
                Self::Declaration(v) => v.node_id(),
                Self::ImportDeclaration(v) => v.node_id(),
                Self::ExportNamedDeclaration(v) => v.node_id(),
                Self::ExportDefaultDeclaration(v) => v.node_id(),
                Self::ExportAllDeclaration(v) => v.node_id(),
                Self::TsExportAssignment(v) => v.node_id(),
                Self::TsNamespaceExportDeclaration(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for StmtData<B> {}
impl<B> ::core::hash::Hash for StmtData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::BlockStatement(v) => v.hash(state),
            Self::BreakStatement(v) => v.hash(state),
            Self::ContinueStatement(v) => v.hash(state),
            Self::DebuggerStatement(v) => v.hash(state),
            Self::DoWhileStatement(v) => v.hash(state),
            Self::EmptyStatement(v) => v.hash(state),
            Self::ExpressionStatement(v) => v.hash(state),
            Self::ForInStatement(v) => v.hash(state),
            Self::ForOfStatement(v) => v.hash(state),
            Self::ForStatement(v) => v.hash(state),
            Self::IfStatement(v) => v.hash(state),
            Self::LabeledStatement(v) => v.hash(state),
            Self::ReturnStatement(v) => v.hash(state),
            Self::SwitchStatement(v) => v.hash(state),
            Self::ThrowStatement(v) => v.hash(state),
            Self::TryStatement(v) => v.hash(state),
            Self::WhileStatement(v) => v.hash(state),
            Self::WithStatement(v) => v.hash(state),
            Self::Declaration(v) => v.hash(state),
            Self::ImportDeclaration(v) => v.hash(state),
            Self::ExportNamedDeclaration(v) => v.hash(state),
            Self::ExportDefaultDeclaration(v) => v.hash(state),
            Self::ExportAllDeclaration(v) => v.hash(state),
            Self::TsExportAssignment(v) => v.hash(state),
            Self::TsNamespaceExportDeclaration(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for StmtData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::BlockStatement(v) => f.debug_tuple("BlockStatement").field(v).finish(),
            Self::BreakStatement(v) => f.debug_tuple("BreakStatement").field(v).finish(),
            Self::ContinueStatement(v) => f.debug_tuple("ContinueStatement").field(v).finish(),
            Self::DebuggerStatement(v) => f.debug_tuple("DebuggerStatement").field(v).finish(),
            Self::DoWhileStatement(v) => f.debug_tuple("DoWhileStatement").field(v).finish(),
            Self::EmptyStatement(v) => f.debug_tuple("EmptyStatement").field(v).finish(),
            Self::ExpressionStatement(v) => f.debug_tuple("ExpressionStatement").field(v).finish(),
            Self::ForInStatement(v) => f.debug_tuple("ForInStatement").field(v).finish(),
            Self::ForOfStatement(v) => f.debug_tuple("ForOfStatement").field(v).finish(),
            Self::ForStatement(v) => f.debug_tuple("ForStatement").field(v).finish(),
            Self::IfStatement(v) => f.debug_tuple("IfStatement").field(v).finish(),
            Self::LabeledStatement(v) => f.debug_tuple("LabeledStatement").field(v).finish(),
            Self::ReturnStatement(v) => f.debug_tuple("ReturnStatement").field(v).finish(),
            Self::SwitchStatement(v) => f.debug_tuple("SwitchStatement").field(v).finish(),
            Self::ThrowStatement(v) => f.debug_tuple("ThrowStatement").field(v).finish(),
            Self::TryStatement(v) => f.debug_tuple("TryStatement").field(v).finish(),
            Self::WhileStatement(v) => f.debug_tuple("WhileStatement").field(v).finish(),
            Self::WithStatement(v) => f.debug_tuple("WithStatement").field(v).finish(),
            Self::Declaration(v) => f.debug_tuple("Declaration").field(v).finish(),
            Self::ImportDeclaration(v) => f.debug_tuple("ImportDeclaration").field(v).finish(),
            Self::ExportNamedDeclaration(v) => {
                f.debug_tuple("ExportNamedDeclaration").field(v).finish()
            }
            Self::ExportDefaultDeclaration(v) => {
                f.debug_tuple("ExportDefaultDeclaration").field(v).finish()
            }
            Self::ExportAllDeclaration(v) => {
                f.debug_tuple("ExportAllDeclaration").field(v).finish()
            }
            Self::TsExportAssignment(v) => f.debug_tuple("TsExportAssignment").field(v).finish(),
            Self::TsNamespaceExportDeclaration(v) => f
                .debug_tuple("TsNamespaceExportDeclaration")
                .field(v)
                .finish(),
        }
    }
}
#[repr(C, u8)]
pub enum DeclData<B = Brand<'static>> {
    VariableDeclaration(VariableDeclaration<B>) = NodeKind::VariableDeclaration as u8,
    Function(Function<B>) = NodeKind::Function as u8,
    Class(Class<B>) = NodeKind::Class as u8,
    TsFunction(TsFunction<B>) = NodeKind::TsFunction as u8,
    TsTypeAliasDeclaration(TsTypeAliasDeclaration<B>) = NodeKind::TsTypeAliasDeclaration as u8,
    TsInterfaceDeclaration(TsInterfaceDeclaration<B>) = NodeKind::TsInterfaceDeclaration as u8,
    TsEnumDeclaration(TsEnumDeclaration<B>) = NodeKind::TsEnumDeclaration as u8,
    TsModuleDeclaration(TsModuleDeclaration<B>) = NodeKind::TsModuleDeclaration as u8,
    TsGlobalDeclaration(TsGlobalDeclaration<B>) = NodeKind::TsGlobalDeclaration as u8,
    TsImportEqualsDeclaration(TsImportEqualsDeclaration<B>) =
        NodeKind::TsImportEqualsDeclaration as u8,
}
impl<B> ::core::clone::Clone for DeclData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for DeclData<B> {}
impl<B> ::core::cmp::PartialEq for DeclData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::VariableDeclaration(v) => v.node_id(),
                Self::Function(v) => v.node_id(),
                Self::Class(v) => v.node_id(),
                Self::TsFunction(v) => v.node_id(),
                Self::TsTypeAliasDeclaration(v) => v.node_id(),
                Self::TsInterfaceDeclaration(v) => v.node_id(),
                Self::TsEnumDeclaration(v) => v.node_id(),
                Self::TsModuleDeclaration(v) => v.node_id(),
                Self::TsGlobalDeclaration(v) => v.node_id(),
                Self::TsImportEqualsDeclaration(v) => v.node_id(),
            } == match other {
                Self::VariableDeclaration(v) => v.node_id(),
                Self::Function(v) => v.node_id(),
                Self::Class(v) => v.node_id(),
                Self::TsFunction(v) => v.node_id(),
                Self::TsTypeAliasDeclaration(v) => v.node_id(),
                Self::TsInterfaceDeclaration(v) => v.node_id(),
                Self::TsEnumDeclaration(v) => v.node_id(),
                Self::TsModuleDeclaration(v) => v.node_id(),
                Self::TsGlobalDeclaration(v) => v.node_id(),
                Self::TsImportEqualsDeclaration(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for DeclData<B> {}
impl<B> ::core::hash::Hash for DeclData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::VariableDeclaration(v) => v.hash(state),
            Self::Function(v) => v.hash(state),
            Self::Class(v) => v.hash(state),
            Self::TsFunction(v) => v.hash(state),
            Self::TsTypeAliasDeclaration(v) => v.hash(state),
            Self::TsInterfaceDeclaration(v) => v.hash(state),
            Self::TsEnumDeclaration(v) => v.hash(state),
            Self::TsModuleDeclaration(v) => v.hash(state),
            Self::TsGlobalDeclaration(v) => v.hash(state),
            Self::TsImportEqualsDeclaration(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for DeclData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::VariableDeclaration(v) => f.debug_tuple("VariableDeclaration").field(v).finish(),
            Self::Function(v) => f.debug_tuple("Function").field(v).finish(),
            Self::Class(v) => f.debug_tuple("Class").field(v).finish(),
            Self::TsFunction(v) => f.debug_tuple("TsFunction").field(v).finish(),
            Self::TsTypeAliasDeclaration(v) => {
                f.debug_tuple("TsTypeAliasDeclaration").field(v).finish()
            }
            Self::TsInterfaceDeclaration(v) => {
                f.debug_tuple("TsInterfaceDeclaration").field(v).finish()
            }
            Self::TsEnumDeclaration(v) => f.debug_tuple("TsEnumDeclaration").field(v).finish(),
            Self::TsModuleDeclaration(v) => f.debug_tuple("TsModuleDeclaration").field(v).finish(),
            Self::TsGlobalDeclaration(v) => f.debug_tuple("TsGlobalDeclaration").field(v).finish(),
            Self::TsImportEqualsDeclaration(v) => {
                f.debug_tuple("TsImportEqualsDeclaration").field(v).finish()
            }
        }
    }
}
#[repr(C, u8)]
pub enum ExprData<B = Brand<'static>> {
    IdentifierReference(IdentifierReference<B>) = NodeKind::IdentifierReference as u8,
    ThisExpression(ThisExpression<B>) = NodeKind::ThisExpression as u8,
    Super(Super<B>) = NodeKind::Super as u8,
    MetaProperty(MetaProperty<B>) = NodeKind::MetaProperty as u8,
    StringLiteral(StringLiteral<B>) = NodeKind::StringLiteral as u8,
    NumericLiteral(NumericLiteral<B>) = NodeKind::NumericLiteral as u8,
    BigIntLiteral(BigIntLiteral<B>) = NodeKind::BigIntLiteral as u8,
    BooleanLiteral(BooleanLiteral<B>) = NodeKind::BooleanLiteral as u8,
    NullLiteral(NullLiteral<B>) = NodeKind::NullLiteral as u8,
    RegExpLiteral(RegExpLiteral<B>) = NodeKind::RegExpLiteral as u8,
    TemplateLiteral(TemplateLiteral<B>) = NodeKind::TemplateLiteral as u8,
    BinaryExpression(BinaryExpression<B>) = NodeKind::BinaryExpression as u8,
    LogicalExpression(LogicalExpression<B>) = NodeKind::LogicalExpression as u8,
    UnaryExpression(UnaryExpression<B>) = NodeKind::UnaryExpression as u8,
    UpdateExpression(UpdateExpression<B>) = NodeKind::UpdateExpression as u8,
    AssignmentExpression(AssignmentExpression<B>) = NodeKind::AssignmentExpression as u8,
    ConditionalExpression(ConditionalExpression<B>) = NodeKind::ConditionalExpression as u8,
    SequenceExpression(SequenceExpression<B>) = NodeKind::SequenceExpression as u8,
    MemberExpression(MemberExpression<B>) = NodeKind::MemberExpression as u8,
    CallExpression(CallExpression<B>) = NodeKind::CallExpression as u8,
    ChainExpression(ChainExpression<B>) = NodeKind::ChainExpression as u8,
    NewExpression(NewExpression<B>) = NodeKind::NewExpression as u8,
    TaggedTemplateExpression(TaggedTemplateExpression<B>) =
        NodeKind::TaggedTemplateExpression as u8,
    ArrowFunctionExpression(ArrowFunctionExpression<B>) = NodeKind::ArrowFunctionExpression as u8,
    ArrayExpression(ArrayExpression<B>) = NodeKind::ArrayExpression as u8,
    ObjectExpression(ObjectExpression<B>) = NodeKind::ObjectExpression as u8,
    ParenthesizedExpression(ParenthesizedExpression<B>) = NodeKind::ParenthesizedExpression as u8,
    Function(Function<B>) = NodeKind::Function as u8,
    Class(Class<B>) = NodeKind::Class as u8,
    ImportExpression(ImportExpression<B>) = NodeKind::ImportExpression as u8,
    AwaitExpression(AwaitExpression<B>) = NodeKind::AwaitExpression as u8,
    YieldExpression(YieldExpression<B>) = NodeKind::YieldExpression as u8,
    PrivateIdentifier(PrivateIdentifier<B>) = NodeKind::PrivateIdentifier as u8,
    TsAsExpression(TsAsExpression<B>) = NodeKind::TsAsExpression as u8,
    TsSatisfiesExpression(TsSatisfiesExpression<B>) = NodeKind::TsSatisfiesExpression as u8,
    TsTypeAssertion(TsTypeAssertion<B>) = NodeKind::TsTypeAssertion as u8,
    TsNonNullExpression(TsNonNullExpression<B>) = NodeKind::TsNonNullExpression as u8,
    TsInstantiationExpression(TsInstantiationExpression<B>) =
        NodeKind::TsInstantiationExpression as u8,
    JsxElement(JsxElement<B>) = NodeKind::JsxElement as u8,
    JsxFragment(JsxFragment<B>) = NodeKind::JsxFragment as u8,
}
impl<B> ::core::clone::Clone for ExprData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for ExprData<B> {}
impl<B> ::core::cmp::PartialEq for ExprData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::IdentifierReference(v) => v.node_id(),
                Self::ThisExpression(v) => v.node_id(),
                Self::Super(v) => v.node_id(),
                Self::MetaProperty(v) => v.node_id(),
                Self::StringLiteral(v) => v.node_id(),
                Self::NumericLiteral(v) => v.node_id(),
                Self::BigIntLiteral(v) => v.node_id(),
                Self::BooleanLiteral(v) => v.node_id(),
                Self::NullLiteral(v) => v.node_id(),
                Self::RegExpLiteral(v) => v.node_id(),
                Self::TemplateLiteral(v) => v.node_id(),
                Self::BinaryExpression(v) => v.node_id(),
                Self::LogicalExpression(v) => v.node_id(),
                Self::UnaryExpression(v) => v.node_id(),
                Self::UpdateExpression(v) => v.node_id(),
                Self::AssignmentExpression(v) => v.node_id(),
                Self::ConditionalExpression(v) => v.node_id(),
                Self::SequenceExpression(v) => v.node_id(),
                Self::MemberExpression(v) => v.node_id(),
                Self::CallExpression(v) => v.node_id(),
                Self::ChainExpression(v) => v.node_id(),
                Self::NewExpression(v) => v.node_id(),
                Self::TaggedTemplateExpression(v) => v.node_id(),
                Self::ArrowFunctionExpression(v) => v.node_id(),
                Self::ArrayExpression(v) => v.node_id(),
                Self::ObjectExpression(v) => v.node_id(),
                Self::ParenthesizedExpression(v) => v.node_id(),
                Self::Function(v) => v.node_id(),
                Self::Class(v) => v.node_id(),
                Self::ImportExpression(v) => v.node_id(),
                Self::AwaitExpression(v) => v.node_id(),
                Self::YieldExpression(v) => v.node_id(),
                Self::PrivateIdentifier(v) => v.node_id(),
                Self::TsAsExpression(v) => v.node_id(),
                Self::TsSatisfiesExpression(v) => v.node_id(),
                Self::TsTypeAssertion(v) => v.node_id(),
                Self::TsNonNullExpression(v) => v.node_id(),
                Self::TsInstantiationExpression(v) => v.node_id(),
                Self::JsxElement(v) => v.node_id(),
                Self::JsxFragment(v) => v.node_id(),
            } == match other {
                Self::IdentifierReference(v) => v.node_id(),
                Self::ThisExpression(v) => v.node_id(),
                Self::Super(v) => v.node_id(),
                Self::MetaProperty(v) => v.node_id(),
                Self::StringLiteral(v) => v.node_id(),
                Self::NumericLiteral(v) => v.node_id(),
                Self::BigIntLiteral(v) => v.node_id(),
                Self::BooleanLiteral(v) => v.node_id(),
                Self::NullLiteral(v) => v.node_id(),
                Self::RegExpLiteral(v) => v.node_id(),
                Self::TemplateLiteral(v) => v.node_id(),
                Self::BinaryExpression(v) => v.node_id(),
                Self::LogicalExpression(v) => v.node_id(),
                Self::UnaryExpression(v) => v.node_id(),
                Self::UpdateExpression(v) => v.node_id(),
                Self::AssignmentExpression(v) => v.node_id(),
                Self::ConditionalExpression(v) => v.node_id(),
                Self::SequenceExpression(v) => v.node_id(),
                Self::MemberExpression(v) => v.node_id(),
                Self::CallExpression(v) => v.node_id(),
                Self::ChainExpression(v) => v.node_id(),
                Self::NewExpression(v) => v.node_id(),
                Self::TaggedTemplateExpression(v) => v.node_id(),
                Self::ArrowFunctionExpression(v) => v.node_id(),
                Self::ArrayExpression(v) => v.node_id(),
                Self::ObjectExpression(v) => v.node_id(),
                Self::ParenthesizedExpression(v) => v.node_id(),
                Self::Function(v) => v.node_id(),
                Self::Class(v) => v.node_id(),
                Self::ImportExpression(v) => v.node_id(),
                Self::AwaitExpression(v) => v.node_id(),
                Self::YieldExpression(v) => v.node_id(),
                Self::PrivateIdentifier(v) => v.node_id(),
                Self::TsAsExpression(v) => v.node_id(),
                Self::TsSatisfiesExpression(v) => v.node_id(),
                Self::TsTypeAssertion(v) => v.node_id(),
                Self::TsNonNullExpression(v) => v.node_id(),
                Self::TsInstantiationExpression(v) => v.node_id(),
                Self::JsxElement(v) => v.node_id(),
                Self::JsxFragment(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for ExprData<B> {}
impl<B> ::core::hash::Hash for ExprData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::IdentifierReference(v) => v.hash(state),
            Self::ThisExpression(v) => v.hash(state),
            Self::Super(v) => v.hash(state),
            Self::MetaProperty(v) => v.hash(state),
            Self::StringLiteral(v) => v.hash(state),
            Self::NumericLiteral(v) => v.hash(state),
            Self::BigIntLiteral(v) => v.hash(state),
            Self::BooleanLiteral(v) => v.hash(state),
            Self::NullLiteral(v) => v.hash(state),
            Self::RegExpLiteral(v) => v.hash(state),
            Self::TemplateLiteral(v) => v.hash(state),
            Self::BinaryExpression(v) => v.hash(state),
            Self::LogicalExpression(v) => v.hash(state),
            Self::UnaryExpression(v) => v.hash(state),
            Self::UpdateExpression(v) => v.hash(state),
            Self::AssignmentExpression(v) => v.hash(state),
            Self::ConditionalExpression(v) => v.hash(state),
            Self::SequenceExpression(v) => v.hash(state),
            Self::MemberExpression(v) => v.hash(state),
            Self::CallExpression(v) => v.hash(state),
            Self::ChainExpression(v) => v.hash(state),
            Self::NewExpression(v) => v.hash(state),
            Self::TaggedTemplateExpression(v) => v.hash(state),
            Self::ArrowFunctionExpression(v) => v.hash(state),
            Self::ArrayExpression(v) => v.hash(state),
            Self::ObjectExpression(v) => v.hash(state),
            Self::ParenthesizedExpression(v) => v.hash(state),
            Self::Function(v) => v.hash(state),
            Self::Class(v) => v.hash(state),
            Self::ImportExpression(v) => v.hash(state),
            Self::AwaitExpression(v) => v.hash(state),
            Self::YieldExpression(v) => v.hash(state),
            Self::PrivateIdentifier(v) => v.hash(state),
            Self::TsAsExpression(v) => v.hash(state),
            Self::TsSatisfiesExpression(v) => v.hash(state),
            Self::TsTypeAssertion(v) => v.hash(state),
            Self::TsNonNullExpression(v) => v.hash(state),
            Self::TsInstantiationExpression(v) => v.hash(state),
            Self::JsxElement(v) => v.hash(state),
            Self::JsxFragment(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for ExprData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::IdentifierReference(v) => f.debug_tuple("IdentifierReference").field(v).finish(),
            Self::ThisExpression(v) => f.debug_tuple("ThisExpression").field(v).finish(),
            Self::Super(v) => f.debug_tuple("Super").field(v).finish(),
            Self::MetaProperty(v) => f.debug_tuple("MetaProperty").field(v).finish(),
            Self::StringLiteral(v) => f.debug_tuple("StringLiteral").field(v).finish(),
            Self::NumericLiteral(v) => f.debug_tuple("NumericLiteral").field(v).finish(),
            Self::BigIntLiteral(v) => f.debug_tuple("BigIntLiteral").field(v).finish(),
            Self::BooleanLiteral(v) => f.debug_tuple("BooleanLiteral").field(v).finish(),
            Self::NullLiteral(v) => f.debug_tuple("NullLiteral").field(v).finish(),
            Self::RegExpLiteral(v) => f.debug_tuple("RegExpLiteral").field(v).finish(),
            Self::TemplateLiteral(v) => f.debug_tuple("TemplateLiteral").field(v).finish(),
            Self::BinaryExpression(v) => f.debug_tuple("BinaryExpression").field(v).finish(),
            Self::LogicalExpression(v) => f.debug_tuple("LogicalExpression").field(v).finish(),
            Self::UnaryExpression(v) => f.debug_tuple("UnaryExpression").field(v).finish(),
            Self::UpdateExpression(v) => f.debug_tuple("UpdateExpression").field(v).finish(),
            Self::AssignmentExpression(v) => {
                f.debug_tuple("AssignmentExpression").field(v).finish()
            }
            Self::ConditionalExpression(v) => {
                f.debug_tuple("ConditionalExpression").field(v).finish()
            }
            Self::SequenceExpression(v) => f.debug_tuple("SequenceExpression").field(v).finish(),
            Self::MemberExpression(v) => f.debug_tuple("MemberExpression").field(v).finish(),
            Self::CallExpression(v) => f.debug_tuple("CallExpression").field(v).finish(),
            Self::ChainExpression(v) => f.debug_tuple("ChainExpression").field(v).finish(),
            Self::NewExpression(v) => f.debug_tuple("NewExpression").field(v).finish(),
            Self::TaggedTemplateExpression(v) => {
                f.debug_tuple("TaggedTemplateExpression").field(v).finish()
            }
            Self::ArrowFunctionExpression(v) => {
                f.debug_tuple("ArrowFunctionExpression").field(v).finish()
            }
            Self::ArrayExpression(v) => f.debug_tuple("ArrayExpression").field(v).finish(),
            Self::ObjectExpression(v) => f.debug_tuple("ObjectExpression").field(v).finish(),
            Self::ParenthesizedExpression(v) => {
                f.debug_tuple("ParenthesizedExpression").field(v).finish()
            }
            Self::Function(v) => f.debug_tuple("Function").field(v).finish(),
            Self::Class(v) => f.debug_tuple("Class").field(v).finish(),
            Self::ImportExpression(v) => f.debug_tuple("ImportExpression").field(v).finish(),
            Self::AwaitExpression(v) => f.debug_tuple("AwaitExpression").field(v).finish(),
            Self::YieldExpression(v) => f.debug_tuple("YieldExpression").field(v).finish(),
            Self::PrivateIdentifier(v) => f.debug_tuple("PrivateIdentifier").field(v).finish(),
            Self::TsAsExpression(v) => f.debug_tuple("TsAsExpression").field(v).finish(),
            Self::TsSatisfiesExpression(v) => {
                f.debug_tuple("TsSatisfiesExpression").field(v).finish()
            }
            Self::TsTypeAssertion(v) => f.debug_tuple("TsTypeAssertion").field(v).finish(),
            Self::TsNonNullExpression(v) => f.debug_tuple("TsNonNullExpression").field(v).finish(),
            Self::TsInstantiationExpression(v) => {
                f.debug_tuple("TsInstantiationExpression").field(v).finish()
            }
            Self::JsxElement(v) => f.debug_tuple("JsxElement").field(v).finish(),
            Self::JsxFragment(v) => f.debug_tuple("JsxFragment").field(v).finish(),
        }
    }
}
#[repr(C, u32)]
pub enum BindingPatternData<B = Brand<'static>> {
    BindingIdentifier(BindingIdentifier<B>) = 1u32,
    SimpleAssignmentTarget(SimpleAssignmentTarget<B>) = 2u32,
    AssignmentPattern(AssignmentPattern<B>) = 3u32,
    BindingRestElement(BindingRestElement<B>) = 4u32,
    ArrayPattern(ArrayPattern<B>) = 5u32,
    ObjectPattern(ObjectPattern<B>) = 6u32,
}
impl<B> ::core::clone::Clone for BindingPatternData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for BindingPatternData<B> {}
impl<B> ::core::cmp::PartialEq for BindingPatternData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::BindingIdentifier(v) => v.node_id(),
                Self::SimpleAssignmentTarget(v) => v.node_id(),
                Self::AssignmentPattern(v) => v.node_id(),
                Self::BindingRestElement(v) => v.node_id(),
                Self::ArrayPattern(v) => v.node_id(),
                Self::ObjectPattern(v) => v.node_id(),
            } == match other {
                Self::BindingIdentifier(v) => v.node_id(),
                Self::SimpleAssignmentTarget(v) => v.node_id(),
                Self::AssignmentPattern(v) => v.node_id(),
                Self::BindingRestElement(v) => v.node_id(),
                Self::ArrayPattern(v) => v.node_id(),
                Self::ObjectPattern(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for BindingPatternData<B> {}
impl<B> ::core::hash::Hash for BindingPatternData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::BindingIdentifier(v) => v.hash(state),
            Self::SimpleAssignmentTarget(v) => v.hash(state),
            Self::AssignmentPattern(v) => v.hash(state),
            Self::BindingRestElement(v) => v.hash(state),
            Self::ArrayPattern(v) => v.hash(state),
            Self::ObjectPattern(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for BindingPatternData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::BindingIdentifier(v) => f.debug_tuple("BindingIdentifier").field(v).finish(),
            Self::SimpleAssignmentTarget(v) => {
                f.debug_tuple("SimpleAssignmentTarget").field(v).finish()
            }
            Self::AssignmentPattern(v) => f.debug_tuple("AssignmentPattern").field(v).finish(),
            Self::BindingRestElement(v) => f.debug_tuple("BindingRestElement").field(v).finish(),
            Self::ArrayPattern(v) => f.debug_tuple("ArrayPattern").field(v).finish(),
            Self::ObjectPattern(v) => f.debug_tuple("ObjectPattern").field(v).finish(),
        }
    }
}
#[repr(C, u32)]
pub enum AssignmentTargetData<B = Brand<'static>> {
    SimpleAssignmentTarget(SimpleAssignmentTarget<B>) = 1u32,
    ArrayAssignmentTarget(ArrayPattern<B>) = 2u32,
    ObjectAssignmentTarget(ObjectPattern<B>) = 3u32,
}
impl<B> ::core::clone::Clone for AssignmentTargetData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for AssignmentTargetData<B> {}
impl<B> ::core::cmp::PartialEq for AssignmentTargetData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::SimpleAssignmentTarget(v) => v.node_id(),
                Self::ArrayAssignmentTarget(v) => v.node_id(),
                Self::ObjectAssignmentTarget(v) => v.node_id(),
            } == match other {
                Self::SimpleAssignmentTarget(v) => v.node_id(),
                Self::ArrayAssignmentTarget(v) => v.node_id(),
                Self::ObjectAssignmentTarget(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for AssignmentTargetData<B> {}
impl<B> ::core::hash::Hash for AssignmentTargetData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::SimpleAssignmentTarget(v) => v.hash(state),
            Self::ArrayAssignmentTarget(v) => v.hash(state),
            Self::ObjectAssignmentTarget(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for AssignmentTargetData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::SimpleAssignmentTarget(v) => {
                f.debug_tuple("SimpleAssignmentTarget").field(v).finish()
            }
            Self::ArrayAssignmentTarget(v) => {
                f.debug_tuple("ArrayAssignmentTarget").field(v).finish()
            }
            Self::ObjectAssignmentTarget(v) => {
                f.debug_tuple("ObjectAssignmentTarget").field(v).finish()
            }
        }
    }
}
#[repr(C, u8)]
pub enum SimpleAssignmentTargetData<B = Brand<'static>> {
    IdentifierReference(IdentifierReference<B>) = NodeKind::IdentifierReference as u8,
    MemberExpression(MemberExpression<B>) = NodeKind::MemberExpression as u8,
    TsAsExpression(TsAsExpression<B>) = NodeKind::TsAsExpression as u8,
    TsSatisfiesExpression(TsSatisfiesExpression<B>) = NodeKind::TsSatisfiesExpression as u8,
    TsTypeAssertion(TsTypeAssertion<B>) = NodeKind::TsTypeAssertion as u8,
    TsNonNullExpression(TsNonNullExpression<B>) = NodeKind::TsNonNullExpression as u8,
}
impl<B> ::core::clone::Clone for SimpleAssignmentTargetData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for SimpleAssignmentTargetData<B> {}
impl<B> ::core::cmp::PartialEq for SimpleAssignmentTargetData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::IdentifierReference(v) => v.node_id(),
                Self::MemberExpression(v) => v.node_id(),
                Self::TsAsExpression(v) => v.node_id(),
                Self::TsSatisfiesExpression(v) => v.node_id(),
                Self::TsTypeAssertion(v) => v.node_id(),
                Self::TsNonNullExpression(v) => v.node_id(),
            } == match other {
                Self::IdentifierReference(v) => v.node_id(),
                Self::MemberExpression(v) => v.node_id(),
                Self::TsAsExpression(v) => v.node_id(),
                Self::TsSatisfiesExpression(v) => v.node_id(),
                Self::TsTypeAssertion(v) => v.node_id(),
                Self::TsNonNullExpression(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for SimpleAssignmentTargetData<B> {}
impl<B> ::core::hash::Hash for SimpleAssignmentTargetData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::IdentifierReference(v) => v.hash(state),
            Self::MemberExpression(v) => v.hash(state),
            Self::TsAsExpression(v) => v.hash(state),
            Self::TsSatisfiesExpression(v) => v.hash(state),
            Self::TsTypeAssertion(v) => v.hash(state),
            Self::TsNonNullExpression(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for SimpleAssignmentTargetData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::IdentifierReference(v) => f.debug_tuple("IdentifierReference").field(v).finish(),
            Self::MemberExpression(v) => f.debug_tuple("MemberExpression").field(v).finish(),
            Self::TsAsExpression(v) => f.debug_tuple("TsAsExpression").field(v).finish(),
            Self::TsSatisfiesExpression(v) => {
                f.debug_tuple("TsSatisfiesExpression").field(v).finish()
            }
            Self::TsTypeAssertion(v) => f.debug_tuple("TsTypeAssertion").field(v).finish(),
            Self::TsNonNullExpression(v) => f.debug_tuple("TsNonNullExpression").field(v).finish(),
        }
    }
}
#[repr(C, u32)]
pub enum PropertyKeyData<B = Brand<'static>> {
    IdentifierName(IdentifierName<B>) = 1u32,
    Expr(Expr<B>) = 2u32,
}
impl<B> ::core::clone::Clone for PropertyKeyData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for PropertyKeyData<B> {}
impl<B> ::core::cmp::PartialEq for PropertyKeyData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::IdentifierName(v) => v.node_id(),
                Self::Expr(v) => v.node_id(),
            } == match other {
                Self::IdentifierName(v) => v.node_id(),
                Self::Expr(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for PropertyKeyData<B> {}
impl<B> ::core::hash::Hash for PropertyKeyData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::IdentifierName(v) => v.hash(state),
            Self::Expr(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for PropertyKeyData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::IdentifierName(v) => f.debug_tuple("IdentifierName").field(v).finish(),
            Self::Expr(v) => f.debug_tuple("Expr").field(v).finish(),
        }
    }
}
#[repr(C, u8)]
pub enum ModuleExportNameData<B = Brand<'static>> {
    IdentifierName(IdentifierName<B>) = NodeKind::IdentifierName as u8,
    StringLiteral(StringLiteral<B>) = NodeKind::StringLiteral as u8,
}
impl<B> ::core::clone::Clone for ModuleExportNameData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for ModuleExportNameData<B> {}
impl<B> ::core::cmp::PartialEq for ModuleExportNameData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::IdentifierName(v) => v.node_id(),
                Self::StringLiteral(v) => v.node_id(),
            } == match other {
                Self::IdentifierName(v) => v.node_id(),
                Self::StringLiteral(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for ModuleExportNameData<B> {}
impl<B> ::core::hash::Hash for ModuleExportNameData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::IdentifierName(v) => v.hash(state),
            Self::StringLiteral(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for ModuleExportNameData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::IdentifierName(v) => f.debug_tuple("IdentifierName").field(v).finish(),
            Self::StringLiteral(v) => f.debug_tuple("StringLiteral").field(v).finish(),
        }
    }
}
#[repr(C, u32)]
pub enum ArgumentData<B = Brand<'static>> {
    Expr(Expr<B>) = 1u32,
    SpreadElement(SpreadElement<B>) = 2u32,
}
impl<B> ::core::clone::Clone for ArgumentData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for ArgumentData<B> {}
impl<B> ::core::cmp::PartialEq for ArgumentData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::Expr(v) => v.node_id(),
                Self::SpreadElement(v) => v.node_id(),
            } == match other {
                Self::Expr(v) => v.node_id(),
                Self::SpreadElement(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for ArgumentData<B> {}
impl<B> ::core::hash::Hash for ArgumentData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::Expr(v) => v.hash(state),
            Self::SpreadElement(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for ArgumentData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::Expr(v) => f.debug_tuple("Expr").field(v).finish(),
            Self::SpreadElement(v) => f.debug_tuple("SpreadElement").field(v).finish(),
        }
    }
}
#[repr(C, u8)]
pub enum ObjectPropertyKindData<B = Brand<'static>> {
    ObjectProperty(ObjectProperty<B>) = NodeKind::ObjectProperty as u8,
    SpreadElement(SpreadElement<B>) = NodeKind::SpreadElement as u8,
}
impl<B> ::core::clone::Clone for ObjectPropertyKindData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for ObjectPropertyKindData<B> {}
impl<B> ::core::cmp::PartialEq for ObjectPropertyKindData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::ObjectProperty(v) => v.node_id(),
                Self::SpreadElement(v) => v.node_id(),
            } == match other {
                Self::ObjectProperty(v) => v.node_id(),
                Self::SpreadElement(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for ObjectPropertyKindData<B> {}
impl<B> ::core::hash::Hash for ObjectPropertyKindData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::ObjectProperty(v) => v.hash(state),
            Self::SpreadElement(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for ObjectPropertyKindData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::ObjectProperty(v) => f.debug_tuple("ObjectProperty").field(v).finish(),
            Self::SpreadElement(v) => f.debug_tuple("SpreadElement").field(v).finish(),
        }
    }
}
#[repr(C, u32)]
pub enum ForStatementInitData<B = Brand<'static>> {
    VariableDeclaration(VariableDeclaration<B>) = 1u32,
    Expr(Expr<B>) = 2u32,
}
impl<B> ::core::clone::Clone for ForStatementInitData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for ForStatementInitData<B> {}
impl<B> ::core::cmp::PartialEq for ForStatementInitData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::VariableDeclaration(v) => v.node_id(),
                Self::Expr(v) => v.node_id(),
            } == match other {
                Self::VariableDeclaration(v) => v.node_id(),
                Self::Expr(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for ForStatementInitData<B> {}
impl<B> ::core::hash::Hash for ForStatementInitData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::VariableDeclaration(v) => v.hash(state),
            Self::Expr(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for ForStatementInitData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::VariableDeclaration(v) => f.debug_tuple("VariableDeclaration").field(v).finish(),
            Self::Expr(v) => f.debug_tuple("Expr").field(v).finish(),
        }
    }
}
#[repr(C, u32)]
pub enum ForStatementLeftData<B = Brand<'static>> {
    VariableDeclaration(VariableDeclaration<B>) = 1u32,
    AssignmentTarget(AssignmentTarget<B>) = 2u32,
}
impl<B> ::core::clone::Clone for ForStatementLeftData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for ForStatementLeftData<B> {}
impl<B> ::core::cmp::PartialEq for ForStatementLeftData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::VariableDeclaration(v) => v.node_id(),
                Self::AssignmentTarget(v) => v.node_id(),
            } == match other {
                Self::VariableDeclaration(v) => v.node_id(),
                Self::AssignmentTarget(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for ForStatementLeftData<B> {}
impl<B> ::core::hash::Hash for ForStatementLeftData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::VariableDeclaration(v) => v.hash(state),
            Self::AssignmentTarget(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for ForStatementLeftData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::VariableDeclaration(v) => f.debug_tuple("VariableDeclaration").field(v).finish(),
            Self::AssignmentTarget(v) => f.debug_tuple("AssignmentTarget").field(v).finish(),
        }
    }
}
#[repr(C, u32)]
pub enum ArrowFunctionBodyData<B = Brand<'static>> {
    FunctionBody(FunctionBody<B>) = 1u32,
    Expr(Expr<B>) = 2u32,
}
impl<B> ::core::clone::Clone for ArrowFunctionBodyData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for ArrowFunctionBodyData<B> {}
impl<B> ::core::cmp::PartialEq for ArrowFunctionBodyData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::FunctionBody(v) => v.node_id(),
                Self::Expr(v) => v.node_id(),
            } == match other {
                Self::FunctionBody(v) => v.node_id(),
                Self::Expr(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for ArrowFunctionBodyData<B> {}
impl<B> ::core::hash::Hash for ArrowFunctionBodyData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::FunctionBody(v) => v.hash(state),
            Self::Expr(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for ArrowFunctionBodyData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::FunctionBody(v) => f.debug_tuple("FunctionBody").field(v).finish(),
            Self::Expr(v) => f.debug_tuple("Expr").field(v).finish(),
        }
    }
}
#[repr(C, u8)]
pub enum FormalParameterItemData<B = Brand<'static>> {
    FormalParameter(FormalParameter<B>) = NodeKind::FormalParameter as u8,
    TsParameterProperty(TsParameterProperty<B>) = NodeKind::TsParameterProperty as u8,
}
impl<B> ::core::clone::Clone for FormalParameterItemData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for FormalParameterItemData<B> {}
impl<B> ::core::cmp::PartialEq for FormalParameterItemData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::FormalParameter(v) => v.node_id(),
                Self::TsParameterProperty(v) => v.node_id(),
            } == match other {
                Self::FormalParameter(v) => v.node_id(),
                Self::TsParameterProperty(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for FormalParameterItemData<B> {}
impl<B> ::core::hash::Hash for FormalParameterItemData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::FormalParameter(v) => v.hash(state),
            Self::TsParameterProperty(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for FormalParameterItemData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::FormalParameter(v) => f.debug_tuple("FormalParameter").field(v).finish(),
            Self::TsParameterProperty(v) => f.debug_tuple("TsParameterProperty").field(v).finish(),
        }
    }
}
#[repr(C, u8)]
pub enum FormalParameterPatternData<B = Brand<'static>> {
    BindingIdentifier(BindingIdentifier<B>) = NodeKind::BindingIdentifier as u8,
    ArrayPattern(ArrayPattern<B>) = NodeKind::ArrayPattern as u8,
    ObjectPattern(ObjectPattern<B>) = NodeKind::ObjectPattern as u8,
}
impl<B> ::core::clone::Clone for FormalParameterPatternData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for FormalParameterPatternData<B> {}
impl<B> ::core::cmp::PartialEq for FormalParameterPatternData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::BindingIdentifier(v) => v.node_id(),
                Self::ArrayPattern(v) => v.node_id(),
                Self::ObjectPattern(v) => v.node_id(),
            } == match other {
                Self::BindingIdentifier(v) => v.node_id(),
                Self::ArrayPattern(v) => v.node_id(),
                Self::ObjectPattern(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for FormalParameterPatternData<B> {}
impl<B> ::core::hash::Hash for FormalParameterPatternData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::BindingIdentifier(v) => v.hash(state),
            Self::ArrayPattern(v) => v.hash(state),
            Self::ObjectPattern(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for FormalParameterPatternData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::BindingIdentifier(v) => f.debug_tuple("BindingIdentifier").field(v).finish(),
            Self::ArrayPattern(v) => f.debug_tuple("ArrayPattern").field(v).finish(),
            Self::ObjectPattern(v) => f.debug_tuple("ObjectPattern").field(v).finish(),
        }
    }
}
#[repr(C, u8)]
pub enum ClassElementData<B = Brand<'static>> {
    MethodDefinition(MethodDefinition<B>) = NodeKind::MethodDefinition as u8,
    PropertyDefinition(PropertyDefinition<B>) = NodeKind::PropertyDefinition as u8,
    StaticBlock(StaticBlock<B>) = NodeKind::StaticBlock as u8,
    TsMethodDefinition(TsMethodDefinition<B>) = NodeKind::TsMethodDefinition as u8,
    TsIndexSignature(TsIndexSignature<B>) = NodeKind::TsIndexSignature as u8,
}
impl<B> ::core::clone::Clone for ClassElementData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for ClassElementData<B> {}
impl<B> ::core::cmp::PartialEq for ClassElementData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::MethodDefinition(v) => v.node_id(),
                Self::PropertyDefinition(v) => v.node_id(),
                Self::StaticBlock(v) => v.node_id(),
                Self::TsMethodDefinition(v) => v.node_id(),
                Self::TsIndexSignature(v) => v.node_id(),
            } == match other {
                Self::MethodDefinition(v) => v.node_id(),
                Self::PropertyDefinition(v) => v.node_id(),
                Self::StaticBlock(v) => v.node_id(),
                Self::TsMethodDefinition(v) => v.node_id(),
                Self::TsIndexSignature(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for ClassElementData<B> {}
impl<B> ::core::hash::Hash for ClassElementData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::MethodDefinition(v) => v.hash(state),
            Self::PropertyDefinition(v) => v.hash(state),
            Self::StaticBlock(v) => v.hash(state),
            Self::TsMethodDefinition(v) => v.hash(state),
            Self::TsIndexSignature(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for ClassElementData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::MethodDefinition(v) => f.debug_tuple("MethodDefinition").field(v).finish(),
            Self::PropertyDefinition(v) => f.debug_tuple("PropertyDefinition").field(v).finish(),
            Self::StaticBlock(v) => f.debug_tuple("StaticBlock").field(v).finish(),
            Self::TsMethodDefinition(v) => f.debug_tuple("TsMethodDefinition").field(v).finish(),
            Self::TsIndexSignature(v) => f.debug_tuple("TsIndexSignature").field(v).finish(),
        }
    }
}
#[repr(C, u8)]
pub enum ImportDeclarationSpecifierData<B = Brand<'static>> {
    ImportSpecifier(ImportSpecifier<B>) = NodeKind::ImportSpecifier as u8,
    ImportDefaultSpecifier(ImportDefaultSpecifier<B>) = NodeKind::ImportDefaultSpecifier as u8,
    ImportNamespaceSpecifier(ImportNamespaceSpecifier<B>) =
        NodeKind::ImportNamespaceSpecifier as u8,
}
impl<B> ::core::clone::Clone for ImportDeclarationSpecifierData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for ImportDeclarationSpecifierData<B> {}
impl<B> ::core::cmp::PartialEq for ImportDeclarationSpecifierData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::ImportSpecifier(v) => v.node_id(),
                Self::ImportDefaultSpecifier(v) => v.node_id(),
                Self::ImportNamespaceSpecifier(v) => v.node_id(),
            } == match other {
                Self::ImportSpecifier(v) => v.node_id(),
                Self::ImportDefaultSpecifier(v) => v.node_id(),
                Self::ImportNamespaceSpecifier(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for ImportDeclarationSpecifierData<B> {}
impl<B> ::core::hash::Hash for ImportDeclarationSpecifierData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::ImportSpecifier(v) => v.hash(state),
            Self::ImportDefaultSpecifier(v) => v.hash(state),
            Self::ImportNamespaceSpecifier(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for ImportDeclarationSpecifierData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::ImportSpecifier(v) => f.debug_tuple("ImportSpecifier").field(v).finish(),
            Self::ImportDefaultSpecifier(v) => {
                f.debug_tuple("ImportDefaultSpecifier").field(v).finish()
            }
            Self::ImportNamespaceSpecifier(v) => {
                f.debug_tuple("ImportNamespaceSpecifier").field(v).finish()
            }
        }
    }
}
#[repr(C, u32)]
pub enum ExportDefaultDeclarationKindData<B = Brand<'static>> {
    Expr(Expr<B>) = 1u32,
    Function(Function<B>) = 2u32,
    Class(Class<B>) = 3u32,
    TsFunction(TsFunction<B>) = 4u32,
    TsInterfaceDeclaration(TsInterfaceDeclaration<B>) = 5u32,
}
impl<B> ::core::clone::Clone for ExportDefaultDeclarationKindData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for ExportDefaultDeclarationKindData<B> {}
impl<B> ::core::cmp::PartialEq for ExportDefaultDeclarationKindData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::Expr(v) => v.node_id(),
                Self::Function(v) => v.node_id(),
                Self::Class(v) => v.node_id(),
                Self::TsFunction(v) => v.node_id(),
                Self::TsInterfaceDeclaration(v) => v.node_id(),
            } == match other {
                Self::Expr(v) => v.node_id(),
                Self::Function(v) => v.node_id(),
                Self::Class(v) => v.node_id(),
                Self::TsFunction(v) => v.node_id(),
                Self::TsInterfaceDeclaration(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for ExportDefaultDeclarationKindData<B> {}
impl<B> ::core::hash::Hash for ExportDefaultDeclarationKindData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::Expr(v) => v.hash(state),
            Self::Function(v) => v.hash(state),
            Self::Class(v) => v.hash(state),
            Self::TsFunction(v) => v.hash(state),
            Self::TsInterfaceDeclaration(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for ExportDefaultDeclarationKindData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::Expr(v) => f.debug_tuple("Expr").field(v).finish(),
            Self::Function(v) => f.debug_tuple("Function").field(v).finish(),
            Self::Class(v) => f.debug_tuple("Class").field(v).finish(),
            Self::TsFunction(v) => f.debug_tuple("TsFunction").field(v).finish(),
            Self::TsInterfaceDeclaration(v) => {
                f.debug_tuple("TsInterfaceDeclaration").field(v).finish()
            }
        }
    }
}
#[repr(C, u8)]
pub enum TsTypeData<B = Brand<'static>> {
    TsAnyKeyword(TsAnyKeyword<B>) = NodeKind::TsAnyKeyword as u8,
    TsUnknownKeyword(TsUnknownKeyword<B>) = NodeKind::TsUnknownKeyword as u8,
    TsNeverKeyword(TsNeverKeyword<B>) = NodeKind::TsNeverKeyword as u8,
    TsVoidKeyword(TsVoidKeyword<B>) = NodeKind::TsVoidKeyword as u8,
    TsNullKeyword(TsNullKeyword<B>) = NodeKind::TsNullKeyword as u8,
    TsUndefinedKeyword(TsUndefinedKeyword<B>) = NodeKind::TsUndefinedKeyword as u8,
    TsStringKeyword(TsStringKeyword<B>) = NodeKind::TsStringKeyword as u8,
    TsNumberKeyword(TsNumberKeyword<B>) = NodeKind::TsNumberKeyword as u8,
    TsBigIntKeyword(TsBigIntKeyword<B>) = NodeKind::TsBigIntKeyword as u8,
    TsBooleanKeyword(TsBooleanKeyword<B>) = NodeKind::TsBooleanKeyword as u8,
    TsSymbolKeyword(TsSymbolKeyword<B>) = NodeKind::TsSymbolKeyword as u8,
    TsObjectKeyword(TsObjectKeyword<B>) = NodeKind::TsObjectKeyword as u8,
    TsIntrinsicKeyword(TsIntrinsicKeyword<B>) = NodeKind::TsIntrinsicKeyword as u8,
    TsThisType(TsThisType<B>) = NodeKind::TsThisType as u8,
    TsTypeReference(TsTypeReference<B>) = NodeKind::TsTypeReference as u8,
    TsTypeQuery(TsTypeQuery<B>) = NodeKind::TsTypeQuery as u8,
    TsImportType(TsImportType<B>) = NodeKind::TsImportType as u8,
    TsLiteralType(TsLiteralType<B>) = NodeKind::TsLiteralType as u8,
    TsTemplateLiteralType(TsTemplateLiteralType<B>) = NodeKind::TsTemplateLiteralType as u8,
    TsArrayType(TsArrayType<B>) = NodeKind::TsArrayType as u8,
    TsIndexedAccessType(TsIndexedAccessType<B>) = NodeKind::TsIndexedAccessType as u8,
    TsTupleType(TsTupleType<B>) = NodeKind::TsTupleType as u8,
    TsOptionalType(TsOptionalType<B>) = NodeKind::TsOptionalType as u8,
    TsRestType(TsRestType<B>) = NodeKind::TsRestType as u8,
    TsJsDocNullableType(TsJsDocNullableType<B>) = NodeKind::TsJsDocNullableType as u8,
    TsJsDocNonNullableType(TsJsDocNonNullableType<B>) = NodeKind::TsJsDocNonNullableType as u8,
    TsJsDocUnknownType(TsJsDocUnknownType<B>) = NodeKind::TsJsDocUnknownType as u8,
    TsUnionType(TsUnionType<B>) = NodeKind::TsUnionType as u8,
    TsIntersectionType(TsIntersectionType<B>) = NodeKind::TsIntersectionType as u8,
    TsConditionalType(TsConditionalType<B>) = NodeKind::TsConditionalType as u8,
    TsInferType(TsInferType<B>) = NodeKind::TsInferType as u8,
    TsTypeOperator(TsTypeOperator<B>) = NodeKind::TsTypeOperator as u8,
    TsParenthesizedType(TsParenthesizedType<B>) = NodeKind::TsParenthesizedType as u8,
    TsFunctionType(TsFunctionType<B>) = NodeKind::TsFunctionType as u8,
    TsConstructorType(TsConstructorType<B>) = NodeKind::TsConstructorType as u8,
    TsTypePredicate(TsTypePredicate<B>) = NodeKind::TsTypePredicate as u8,
    TsTypeLiteral(TsTypeLiteral<B>) = NodeKind::TsTypeLiteral as u8,
    TsMappedType(TsMappedType<B>) = NodeKind::TsMappedType as u8,
}
impl<B> ::core::clone::Clone for TsTypeData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for TsTypeData<B> {}
impl<B> ::core::cmp::PartialEq for TsTypeData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::TsAnyKeyword(v) => v.node_id(),
                Self::TsUnknownKeyword(v) => v.node_id(),
                Self::TsNeverKeyword(v) => v.node_id(),
                Self::TsVoidKeyword(v) => v.node_id(),
                Self::TsNullKeyword(v) => v.node_id(),
                Self::TsUndefinedKeyword(v) => v.node_id(),
                Self::TsStringKeyword(v) => v.node_id(),
                Self::TsNumberKeyword(v) => v.node_id(),
                Self::TsBigIntKeyword(v) => v.node_id(),
                Self::TsBooleanKeyword(v) => v.node_id(),
                Self::TsSymbolKeyword(v) => v.node_id(),
                Self::TsObjectKeyword(v) => v.node_id(),
                Self::TsIntrinsicKeyword(v) => v.node_id(),
                Self::TsThisType(v) => v.node_id(),
                Self::TsTypeReference(v) => v.node_id(),
                Self::TsTypeQuery(v) => v.node_id(),
                Self::TsImportType(v) => v.node_id(),
                Self::TsLiteralType(v) => v.node_id(),
                Self::TsTemplateLiteralType(v) => v.node_id(),
                Self::TsArrayType(v) => v.node_id(),
                Self::TsIndexedAccessType(v) => v.node_id(),
                Self::TsTupleType(v) => v.node_id(),
                Self::TsOptionalType(v) => v.node_id(),
                Self::TsRestType(v) => v.node_id(),
                Self::TsJsDocNullableType(v) => v.node_id(),
                Self::TsJsDocNonNullableType(v) => v.node_id(),
                Self::TsJsDocUnknownType(v) => v.node_id(),
                Self::TsUnionType(v) => v.node_id(),
                Self::TsIntersectionType(v) => v.node_id(),
                Self::TsConditionalType(v) => v.node_id(),
                Self::TsInferType(v) => v.node_id(),
                Self::TsTypeOperator(v) => v.node_id(),
                Self::TsParenthesizedType(v) => v.node_id(),
                Self::TsFunctionType(v) => v.node_id(),
                Self::TsConstructorType(v) => v.node_id(),
                Self::TsTypePredicate(v) => v.node_id(),
                Self::TsTypeLiteral(v) => v.node_id(),
                Self::TsMappedType(v) => v.node_id(),
            } == match other {
                Self::TsAnyKeyword(v) => v.node_id(),
                Self::TsUnknownKeyword(v) => v.node_id(),
                Self::TsNeverKeyword(v) => v.node_id(),
                Self::TsVoidKeyword(v) => v.node_id(),
                Self::TsNullKeyword(v) => v.node_id(),
                Self::TsUndefinedKeyword(v) => v.node_id(),
                Self::TsStringKeyword(v) => v.node_id(),
                Self::TsNumberKeyword(v) => v.node_id(),
                Self::TsBigIntKeyword(v) => v.node_id(),
                Self::TsBooleanKeyword(v) => v.node_id(),
                Self::TsSymbolKeyword(v) => v.node_id(),
                Self::TsObjectKeyword(v) => v.node_id(),
                Self::TsIntrinsicKeyword(v) => v.node_id(),
                Self::TsThisType(v) => v.node_id(),
                Self::TsTypeReference(v) => v.node_id(),
                Self::TsTypeQuery(v) => v.node_id(),
                Self::TsImportType(v) => v.node_id(),
                Self::TsLiteralType(v) => v.node_id(),
                Self::TsTemplateLiteralType(v) => v.node_id(),
                Self::TsArrayType(v) => v.node_id(),
                Self::TsIndexedAccessType(v) => v.node_id(),
                Self::TsTupleType(v) => v.node_id(),
                Self::TsOptionalType(v) => v.node_id(),
                Self::TsRestType(v) => v.node_id(),
                Self::TsJsDocNullableType(v) => v.node_id(),
                Self::TsJsDocNonNullableType(v) => v.node_id(),
                Self::TsJsDocUnknownType(v) => v.node_id(),
                Self::TsUnionType(v) => v.node_id(),
                Self::TsIntersectionType(v) => v.node_id(),
                Self::TsConditionalType(v) => v.node_id(),
                Self::TsInferType(v) => v.node_id(),
                Self::TsTypeOperator(v) => v.node_id(),
                Self::TsParenthesizedType(v) => v.node_id(),
                Self::TsFunctionType(v) => v.node_id(),
                Self::TsConstructorType(v) => v.node_id(),
                Self::TsTypePredicate(v) => v.node_id(),
                Self::TsTypeLiteral(v) => v.node_id(),
                Self::TsMappedType(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for TsTypeData<B> {}
impl<B> ::core::hash::Hash for TsTypeData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::TsAnyKeyword(v) => v.hash(state),
            Self::TsUnknownKeyword(v) => v.hash(state),
            Self::TsNeverKeyword(v) => v.hash(state),
            Self::TsVoidKeyword(v) => v.hash(state),
            Self::TsNullKeyword(v) => v.hash(state),
            Self::TsUndefinedKeyword(v) => v.hash(state),
            Self::TsStringKeyword(v) => v.hash(state),
            Self::TsNumberKeyword(v) => v.hash(state),
            Self::TsBigIntKeyword(v) => v.hash(state),
            Self::TsBooleanKeyword(v) => v.hash(state),
            Self::TsSymbolKeyword(v) => v.hash(state),
            Self::TsObjectKeyword(v) => v.hash(state),
            Self::TsIntrinsicKeyword(v) => v.hash(state),
            Self::TsThisType(v) => v.hash(state),
            Self::TsTypeReference(v) => v.hash(state),
            Self::TsTypeQuery(v) => v.hash(state),
            Self::TsImportType(v) => v.hash(state),
            Self::TsLiteralType(v) => v.hash(state),
            Self::TsTemplateLiteralType(v) => v.hash(state),
            Self::TsArrayType(v) => v.hash(state),
            Self::TsIndexedAccessType(v) => v.hash(state),
            Self::TsTupleType(v) => v.hash(state),
            Self::TsOptionalType(v) => v.hash(state),
            Self::TsRestType(v) => v.hash(state),
            Self::TsJsDocNullableType(v) => v.hash(state),
            Self::TsJsDocNonNullableType(v) => v.hash(state),
            Self::TsJsDocUnknownType(v) => v.hash(state),
            Self::TsUnionType(v) => v.hash(state),
            Self::TsIntersectionType(v) => v.hash(state),
            Self::TsConditionalType(v) => v.hash(state),
            Self::TsInferType(v) => v.hash(state),
            Self::TsTypeOperator(v) => v.hash(state),
            Self::TsParenthesizedType(v) => v.hash(state),
            Self::TsFunctionType(v) => v.hash(state),
            Self::TsConstructorType(v) => v.hash(state),
            Self::TsTypePredicate(v) => v.hash(state),
            Self::TsTypeLiteral(v) => v.hash(state),
            Self::TsMappedType(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for TsTypeData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::TsAnyKeyword(v) => f.debug_tuple("TsAnyKeyword").field(v).finish(),
            Self::TsUnknownKeyword(v) => f.debug_tuple("TsUnknownKeyword").field(v).finish(),
            Self::TsNeverKeyword(v) => f.debug_tuple("TsNeverKeyword").field(v).finish(),
            Self::TsVoidKeyword(v) => f.debug_tuple("TsVoidKeyword").field(v).finish(),
            Self::TsNullKeyword(v) => f.debug_tuple("TsNullKeyword").field(v).finish(),
            Self::TsUndefinedKeyword(v) => f.debug_tuple("TsUndefinedKeyword").field(v).finish(),
            Self::TsStringKeyword(v) => f.debug_tuple("TsStringKeyword").field(v).finish(),
            Self::TsNumberKeyword(v) => f.debug_tuple("TsNumberKeyword").field(v).finish(),
            Self::TsBigIntKeyword(v) => f.debug_tuple("TsBigIntKeyword").field(v).finish(),
            Self::TsBooleanKeyword(v) => f.debug_tuple("TsBooleanKeyword").field(v).finish(),
            Self::TsSymbolKeyword(v) => f.debug_tuple("TsSymbolKeyword").field(v).finish(),
            Self::TsObjectKeyword(v) => f.debug_tuple("TsObjectKeyword").field(v).finish(),
            Self::TsIntrinsicKeyword(v) => f.debug_tuple("TsIntrinsicKeyword").field(v).finish(),
            Self::TsThisType(v) => f.debug_tuple("TsThisType").field(v).finish(),
            Self::TsTypeReference(v) => f.debug_tuple("TsTypeReference").field(v).finish(),
            Self::TsTypeQuery(v) => f.debug_tuple("TsTypeQuery").field(v).finish(),
            Self::TsImportType(v) => f.debug_tuple("TsImportType").field(v).finish(),
            Self::TsLiteralType(v) => f.debug_tuple("TsLiteralType").field(v).finish(),
            Self::TsTemplateLiteralType(v) => {
                f.debug_tuple("TsTemplateLiteralType").field(v).finish()
            }
            Self::TsArrayType(v) => f.debug_tuple("TsArrayType").field(v).finish(),
            Self::TsIndexedAccessType(v) => f.debug_tuple("TsIndexedAccessType").field(v).finish(),
            Self::TsTupleType(v) => f.debug_tuple("TsTupleType").field(v).finish(),
            Self::TsOptionalType(v) => f.debug_tuple("TsOptionalType").field(v).finish(),
            Self::TsRestType(v) => f.debug_tuple("TsRestType").field(v).finish(),
            Self::TsJsDocNullableType(v) => f.debug_tuple("TsJsDocNullableType").field(v).finish(),
            Self::TsJsDocNonNullableType(v) => {
                f.debug_tuple("TsJsDocNonNullableType").field(v).finish()
            }
            Self::TsJsDocUnknownType(v) => f.debug_tuple("TsJsDocUnknownType").field(v).finish(),
            Self::TsUnionType(v) => f.debug_tuple("TsUnionType").field(v).finish(),
            Self::TsIntersectionType(v) => f.debug_tuple("TsIntersectionType").field(v).finish(),
            Self::TsConditionalType(v) => f.debug_tuple("TsConditionalType").field(v).finish(),
            Self::TsInferType(v) => f.debug_tuple("TsInferType").field(v).finish(),
            Self::TsTypeOperator(v) => f.debug_tuple("TsTypeOperator").field(v).finish(),
            Self::TsParenthesizedType(v) => f.debug_tuple("TsParenthesizedType").field(v).finish(),
            Self::TsFunctionType(v) => f.debug_tuple("TsFunctionType").field(v).finish(),
            Self::TsConstructorType(v) => f.debug_tuple("TsConstructorType").field(v).finish(),
            Self::TsTypePredicate(v) => f.debug_tuple("TsTypePredicate").field(v).finish(),
            Self::TsTypeLiteral(v) => f.debug_tuple("TsTypeLiteral").field(v).finish(),
            Self::TsMappedType(v) => f.debug_tuple("TsMappedType").field(v).finish(),
        }
    }
}
#[repr(C, u8)]
pub enum TsTypeNameData<B = Brand<'static>> {
    IdentifierReference(IdentifierReference<B>) = NodeKind::IdentifierReference as u8,
    TsQualifiedName(TsQualifiedName<B>) = NodeKind::TsQualifiedName as u8,
}
impl<B> ::core::clone::Clone for TsTypeNameData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for TsTypeNameData<B> {}
impl<B> ::core::cmp::PartialEq for TsTypeNameData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::IdentifierReference(v) => v.node_id(),
                Self::TsQualifiedName(v) => v.node_id(),
            } == match other {
                Self::IdentifierReference(v) => v.node_id(),
                Self::TsQualifiedName(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for TsTypeNameData<B> {}
impl<B> ::core::hash::Hash for TsTypeNameData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::IdentifierReference(v) => v.hash(state),
            Self::TsQualifiedName(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for TsTypeNameData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::IdentifierReference(v) => f.debug_tuple("IdentifierReference").field(v).finish(),
            Self::TsQualifiedName(v) => f.debug_tuple("TsQualifiedName").field(v).finish(),
        }
    }
}
#[repr(C, u8)]
pub enum TsQualifiedNameLeftData<B = Brand<'static>> {
    IdentifierReference(IdentifierReference<B>) = NodeKind::IdentifierReference as u8,
    IdentifierName(IdentifierName<B>) = NodeKind::IdentifierName as u8,
    BindingIdentifier(BindingIdentifier<B>) = NodeKind::BindingIdentifier as u8,
    ThisExpression(ThisExpression<B>) = NodeKind::ThisExpression as u8,
    TsQualifiedName(TsQualifiedName<B>) = NodeKind::TsQualifiedName as u8,
}
impl<B> ::core::clone::Clone for TsQualifiedNameLeftData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for TsQualifiedNameLeftData<B> {}
impl<B> ::core::cmp::PartialEq for TsQualifiedNameLeftData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::IdentifierReference(v) => v.node_id(),
                Self::IdentifierName(v) => v.node_id(),
                Self::BindingIdentifier(v) => v.node_id(),
                Self::ThisExpression(v) => v.node_id(),
                Self::TsQualifiedName(v) => v.node_id(),
            } == match other {
                Self::IdentifierReference(v) => v.node_id(),
                Self::IdentifierName(v) => v.node_id(),
                Self::BindingIdentifier(v) => v.node_id(),
                Self::ThisExpression(v) => v.node_id(),
                Self::TsQualifiedName(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for TsQualifiedNameLeftData<B> {}
impl<B> ::core::hash::Hash for TsQualifiedNameLeftData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::IdentifierReference(v) => v.hash(state),
            Self::IdentifierName(v) => v.hash(state),
            Self::BindingIdentifier(v) => v.hash(state),
            Self::ThisExpression(v) => v.hash(state),
            Self::TsQualifiedName(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for TsQualifiedNameLeftData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::IdentifierReference(v) => f.debug_tuple("IdentifierReference").field(v).finish(),
            Self::IdentifierName(v) => f.debug_tuple("IdentifierName").field(v).finish(),
            Self::BindingIdentifier(v) => f.debug_tuple("BindingIdentifier").field(v).finish(),
            Self::ThisExpression(v) => f.debug_tuple("ThisExpression").field(v).finish(),
            Self::TsQualifiedName(v) => f.debug_tuple("TsQualifiedName").field(v).finish(),
        }
    }
}
#[repr(C, u8)]
pub enum TsImportTypeQualifierData<B = Brand<'static>> {
    IdentifierName(IdentifierName<B>) = NodeKind::IdentifierName as u8,
    TsQualifiedName(TsQualifiedName<B>) = NodeKind::TsQualifiedName as u8,
}
impl<B> ::core::clone::Clone for TsImportTypeQualifierData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for TsImportTypeQualifierData<B> {}
impl<B> ::core::cmp::PartialEq for TsImportTypeQualifierData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::IdentifierName(v) => v.node_id(),
                Self::TsQualifiedName(v) => v.node_id(),
            } == match other {
                Self::IdentifierName(v) => v.node_id(),
                Self::TsQualifiedName(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for TsImportTypeQualifierData<B> {}
impl<B> ::core::hash::Hash for TsImportTypeQualifierData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::IdentifierName(v) => v.hash(state),
            Self::TsQualifiedName(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for TsImportTypeQualifierData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::IdentifierName(v) => f.debug_tuple("IdentifierName").field(v).finish(),
            Self::TsQualifiedName(v) => f.debug_tuple("TsQualifiedName").field(v).finish(),
        }
    }
}
#[repr(C, u32)]
pub enum TsTypeQueryExprNameData<B = Brand<'static>> {
    TsTypeName(TsTypeName<B>) = 1u32,
    ThisExpression(ThisExpression<B>) = 2u32,
    TsImportType(TsImportType<B>) = 3u32,
}
impl<B> ::core::clone::Clone for TsTypeQueryExprNameData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for TsTypeQueryExprNameData<B> {}
impl<B> ::core::cmp::PartialEq for TsTypeQueryExprNameData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::TsTypeName(v) => v.node_id(),
                Self::ThisExpression(v) => v.node_id(),
                Self::TsImportType(v) => v.node_id(),
            } == match other {
                Self::TsTypeName(v) => v.node_id(),
                Self::ThisExpression(v) => v.node_id(),
                Self::TsImportType(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for TsTypeQueryExprNameData<B> {}
impl<B> ::core::hash::Hash for TsTypeQueryExprNameData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::TsTypeName(v) => v.hash(state),
            Self::ThisExpression(v) => v.hash(state),
            Self::TsImportType(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for TsTypeQueryExprNameData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::TsTypeName(v) => f.debug_tuple("TsTypeName").field(v).finish(),
            Self::ThisExpression(v) => f.debug_tuple("ThisExpression").field(v).finish(),
            Self::TsImportType(v) => f.debug_tuple("TsImportType").field(v).finish(),
        }
    }
}
#[repr(C, u8)]
pub enum TsLiteralData<B = Brand<'static>> {
    StringLiteral(StringLiteral<B>) = NodeKind::StringLiteral as u8,
    NumericLiteral(NumericLiteral<B>) = NodeKind::NumericLiteral as u8,
    BigIntLiteral(BigIntLiteral<B>) = NodeKind::BigIntLiteral as u8,
    BooleanLiteral(BooleanLiteral<B>) = NodeKind::BooleanLiteral as u8,
    TemplateLiteral(TemplateLiteral<B>) = NodeKind::TemplateLiteral as u8,
    UnaryExpression(UnaryExpression<B>) = NodeKind::UnaryExpression as u8,
}
impl<B> ::core::clone::Clone for TsLiteralData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for TsLiteralData<B> {}
impl<B> ::core::cmp::PartialEq for TsLiteralData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::StringLiteral(v) => v.node_id(),
                Self::NumericLiteral(v) => v.node_id(),
                Self::BigIntLiteral(v) => v.node_id(),
                Self::BooleanLiteral(v) => v.node_id(),
                Self::TemplateLiteral(v) => v.node_id(),
                Self::UnaryExpression(v) => v.node_id(),
            } == match other {
                Self::StringLiteral(v) => v.node_id(),
                Self::NumericLiteral(v) => v.node_id(),
                Self::BigIntLiteral(v) => v.node_id(),
                Self::BooleanLiteral(v) => v.node_id(),
                Self::TemplateLiteral(v) => v.node_id(),
                Self::UnaryExpression(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for TsLiteralData<B> {}
impl<B> ::core::hash::Hash for TsLiteralData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::StringLiteral(v) => v.hash(state),
            Self::NumericLiteral(v) => v.hash(state),
            Self::BigIntLiteral(v) => v.hash(state),
            Self::BooleanLiteral(v) => v.hash(state),
            Self::TemplateLiteral(v) => v.hash(state),
            Self::UnaryExpression(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for TsLiteralData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::StringLiteral(v) => f.debug_tuple("StringLiteral").field(v).finish(),
            Self::NumericLiteral(v) => f.debug_tuple("NumericLiteral").field(v).finish(),
            Self::BigIntLiteral(v) => f.debug_tuple("BigIntLiteral").field(v).finish(),
            Self::BooleanLiteral(v) => f.debug_tuple("BooleanLiteral").field(v).finish(),
            Self::TemplateLiteral(v) => f.debug_tuple("TemplateLiteral").field(v).finish(),
            Self::UnaryExpression(v) => f.debug_tuple("UnaryExpression").field(v).finish(),
        }
    }
}
#[repr(C, u32)]
pub enum TsTupleElementData<B = Brand<'static>> {
    TsType(TsType<B>) = 1u32,
    TsNamedTupleMember(TsNamedTupleMember<B>) = 2u32,
}
impl<B> ::core::clone::Clone for TsTupleElementData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for TsTupleElementData<B> {}
impl<B> ::core::cmp::PartialEq for TsTupleElementData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::TsType(v) => v.node_id(),
                Self::TsNamedTupleMember(v) => v.node_id(),
            } == match other {
                Self::TsType(v) => v.node_id(),
                Self::TsNamedTupleMember(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for TsTupleElementData<B> {}
impl<B> ::core::hash::Hash for TsTupleElementData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::TsType(v) => v.hash(state),
            Self::TsNamedTupleMember(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for TsTupleElementData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::TsType(v) => f.debug_tuple("TsType").field(v).finish(),
            Self::TsNamedTupleMember(v) => f.debug_tuple("TsNamedTupleMember").field(v).finish(),
        }
    }
}
#[repr(C, u8)]
pub enum TsTypeElementData<B = Brand<'static>> {
    TsPropertySignature(TsPropertySignature<B>) = NodeKind::TsPropertySignature as u8,
    TsMethodSignature(TsMethodSignature<B>) = NodeKind::TsMethodSignature as u8,
    TsCallSignatureDeclaration(TsCallSignatureDeclaration<B>) =
        NodeKind::TsCallSignatureDeclaration as u8,
    TsConstructSignatureDeclaration(TsConstructSignatureDeclaration<B>) =
        NodeKind::TsConstructSignatureDeclaration as u8,
    TsIndexSignature(TsIndexSignature<B>) = NodeKind::TsIndexSignature as u8,
}
impl<B> ::core::clone::Clone for TsTypeElementData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for TsTypeElementData<B> {}
impl<B> ::core::cmp::PartialEq for TsTypeElementData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::TsPropertySignature(v) => v.node_id(),
                Self::TsMethodSignature(v) => v.node_id(),
                Self::TsCallSignatureDeclaration(v) => v.node_id(),
                Self::TsConstructSignatureDeclaration(v) => v.node_id(),
                Self::TsIndexSignature(v) => v.node_id(),
            } == match other {
                Self::TsPropertySignature(v) => v.node_id(),
                Self::TsMethodSignature(v) => v.node_id(),
                Self::TsCallSignatureDeclaration(v) => v.node_id(),
                Self::TsConstructSignatureDeclaration(v) => v.node_id(),
                Self::TsIndexSignature(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for TsTypeElementData<B> {}
impl<B> ::core::hash::Hash for TsTypeElementData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::TsPropertySignature(v) => v.hash(state),
            Self::TsMethodSignature(v) => v.hash(state),
            Self::TsCallSignatureDeclaration(v) => v.hash(state),
            Self::TsConstructSignatureDeclaration(v) => v.hash(state),
            Self::TsIndexSignature(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for TsTypeElementData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::TsPropertySignature(v) => f.debug_tuple("TsPropertySignature").field(v).finish(),
            Self::TsMethodSignature(v) => f.debug_tuple("TsMethodSignature").field(v).finish(),
            Self::TsCallSignatureDeclaration(v) => f
                .debug_tuple("TsCallSignatureDeclaration")
                .field(v)
                .finish(),
            Self::TsConstructSignatureDeclaration(v) => f
                .debug_tuple("TsConstructSignatureDeclaration")
                .field(v)
                .finish(),
            Self::TsIndexSignature(v) => f.debug_tuple("TsIndexSignature").field(v).finish(),
        }
    }
}
#[repr(C, u8)]
pub enum TsTypePredicateNameData<B = Brand<'static>> {
    IdentifierName(IdentifierName<B>) = NodeKind::IdentifierName as u8,
    TsThisType(TsThisType<B>) = NodeKind::TsThisType as u8,
}
impl<B> ::core::clone::Clone for TsTypePredicateNameData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for TsTypePredicateNameData<B> {}
impl<B> ::core::cmp::PartialEq for TsTypePredicateNameData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::IdentifierName(v) => v.node_id(),
                Self::TsThisType(v) => v.node_id(),
            } == match other {
                Self::IdentifierName(v) => v.node_id(),
                Self::TsThisType(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for TsTypePredicateNameData<B> {}
impl<B> ::core::hash::Hash for TsTypePredicateNameData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::IdentifierName(v) => v.hash(state),
            Self::TsThisType(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for TsTypePredicateNameData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::IdentifierName(v) => f.debug_tuple("IdentifierName").field(v).finish(),
            Self::TsThisType(v) => f.debug_tuple("TsThisType").field(v).finish(),
        }
    }
}
#[repr(C, u8)]
pub enum TsEnumMemberNameData<B = Brand<'static>> {
    IdentifierName(IdentifierName<B>) = NodeKind::IdentifierName as u8,
    StringLiteral(StringLiteral<B>) = NodeKind::StringLiteral as u8,
    TemplateLiteral(TemplateLiteral<B>) = NodeKind::TemplateLiteral as u8,
}
impl<B> ::core::clone::Clone for TsEnumMemberNameData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for TsEnumMemberNameData<B> {}
impl<B> ::core::cmp::PartialEq for TsEnumMemberNameData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::IdentifierName(v) => v.node_id(),
                Self::StringLiteral(v) => v.node_id(),
                Self::TemplateLiteral(v) => v.node_id(),
            } == match other {
                Self::IdentifierName(v) => v.node_id(),
                Self::StringLiteral(v) => v.node_id(),
                Self::TemplateLiteral(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for TsEnumMemberNameData<B> {}
impl<B> ::core::hash::Hash for TsEnumMemberNameData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::IdentifierName(v) => v.hash(state),
            Self::StringLiteral(v) => v.hash(state),
            Self::TemplateLiteral(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for TsEnumMemberNameData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::IdentifierName(v) => f.debug_tuple("IdentifierName").field(v).finish(),
            Self::StringLiteral(v) => f.debug_tuple("StringLiteral").field(v).finish(),
            Self::TemplateLiteral(v) => f.debug_tuple("TemplateLiteral").field(v).finish(),
        }
    }
}
#[repr(C, u8)]
pub enum TsModuleNameData<B = Brand<'static>> {
    BindingIdentifier(BindingIdentifier<B>) = NodeKind::BindingIdentifier as u8,
    StringLiteral(StringLiteral<B>) = NodeKind::StringLiteral as u8,
    TsQualifiedName(TsQualifiedName<B>) = NodeKind::TsQualifiedName as u8,
}
impl<B> ::core::clone::Clone for TsModuleNameData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for TsModuleNameData<B> {}
impl<B> ::core::cmp::PartialEq for TsModuleNameData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::BindingIdentifier(v) => v.node_id(),
                Self::StringLiteral(v) => v.node_id(),
                Self::TsQualifiedName(v) => v.node_id(),
            } == match other {
                Self::BindingIdentifier(v) => v.node_id(),
                Self::StringLiteral(v) => v.node_id(),
                Self::TsQualifiedName(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for TsModuleNameData<B> {}
impl<B> ::core::hash::Hash for TsModuleNameData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::BindingIdentifier(v) => v.hash(state),
            Self::StringLiteral(v) => v.hash(state),
            Self::TsQualifiedName(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for TsModuleNameData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::BindingIdentifier(v) => f.debug_tuple("BindingIdentifier").field(v).finish(),
            Self::StringLiteral(v) => f.debug_tuple("StringLiteral").field(v).finish(),
            Self::TsQualifiedName(v) => f.debug_tuple("TsQualifiedName").field(v).finish(),
        }
    }
}
#[repr(C, u8)]
pub enum TsModuleBodyData<B = Brand<'static>> {
    TsModuleBlock(TsModuleBlock<B>) = NodeKind::TsModuleBlock as u8,
    TsModuleDeclaration(TsModuleDeclaration<B>) = NodeKind::TsModuleDeclaration as u8,
}
impl<B> ::core::clone::Clone for TsModuleBodyData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for TsModuleBodyData<B> {}
impl<B> ::core::cmp::PartialEq for TsModuleBodyData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::TsModuleBlock(v) => v.node_id(),
                Self::TsModuleDeclaration(v) => v.node_id(),
            } == match other {
                Self::TsModuleBlock(v) => v.node_id(),
                Self::TsModuleDeclaration(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for TsModuleBodyData<B> {}
impl<B> ::core::hash::Hash for TsModuleBodyData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::TsModuleBlock(v) => v.hash(state),
            Self::TsModuleDeclaration(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for TsModuleBodyData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::TsModuleBlock(v) => f.debug_tuple("TsModuleBlock").field(v).finish(),
            Self::TsModuleDeclaration(v) => f.debug_tuple("TsModuleDeclaration").field(v).finish(),
        }
    }
}
#[repr(C, u32)]
pub enum TsModuleReferenceData<B = Brand<'static>> {
    TsTypeName(TsTypeName<B>) = 1u32,
    TsExternalModuleReference(TsExternalModuleReference<B>) = 2u32,
}
impl<B> ::core::clone::Clone for TsModuleReferenceData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for TsModuleReferenceData<B> {}
impl<B> ::core::cmp::PartialEq for TsModuleReferenceData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::TsTypeName(v) => v.node_id(),
                Self::TsExternalModuleReference(v) => v.node_id(),
            } == match other {
                Self::TsTypeName(v) => v.node_id(),
                Self::TsExternalModuleReference(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for TsModuleReferenceData<B> {}
impl<B> ::core::hash::Hash for TsModuleReferenceData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::TsTypeName(v) => v.hash(state),
            Self::TsExternalModuleReference(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for TsModuleReferenceData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::TsTypeName(v) => f.debug_tuple("TsTypeName").field(v).finish(),
            Self::TsExternalModuleReference(v) => {
                f.debug_tuple("TsExternalModuleReference").field(v).finish()
            }
        }
    }
}
#[repr(C, u8)]
pub enum JsxElementNameData<B = Brand<'static>> {
    JsxIdentifier(JsxIdentifier<B>) = NodeKind::JsxIdentifier as u8,
    JsxNamespacedName(JsxNamespacedName<B>) = NodeKind::JsxNamespacedName as u8,
    JsxMemberExpression(JsxMemberExpression<B>) = NodeKind::JsxMemberExpression as u8,
}
impl<B> ::core::clone::Clone for JsxElementNameData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for JsxElementNameData<B> {}
impl<B> ::core::cmp::PartialEq for JsxElementNameData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::JsxIdentifier(v) => v.node_id(),
                Self::JsxNamespacedName(v) => v.node_id(),
                Self::JsxMemberExpression(v) => v.node_id(),
            } == match other {
                Self::JsxIdentifier(v) => v.node_id(),
                Self::JsxNamespacedName(v) => v.node_id(),
                Self::JsxMemberExpression(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for JsxElementNameData<B> {}
impl<B> ::core::hash::Hash for JsxElementNameData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::JsxIdentifier(v) => v.hash(state),
            Self::JsxNamespacedName(v) => v.hash(state),
            Self::JsxMemberExpression(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for JsxElementNameData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::JsxIdentifier(v) => f.debug_tuple("JsxIdentifier").field(v).finish(),
            Self::JsxNamespacedName(v) => f.debug_tuple("JsxNamespacedName").field(v).finish(),
            Self::JsxMemberExpression(v) => f.debug_tuple("JsxMemberExpression").field(v).finish(),
        }
    }
}
#[repr(C, u8)]
pub enum JsxMemberExpressionObjectData<B = Brand<'static>> {
    JsxIdentifier(JsxIdentifier<B>) = NodeKind::JsxIdentifier as u8,
    JsxMemberExpression(JsxMemberExpression<B>) = NodeKind::JsxMemberExpression as u8,
}
impl<B> ::core::clone::Clone for JsxMemberExpressionObjectData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for JsxMemberExpressionObjectData<B> {}
impl<B> ::core::cmp::PartialEq for JsxMemberExpressionObjectData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::JsxIdentifier(v) => v.node_id(),
                Self::JsxMemberExpression(v) => v.node_id(),
            } == match other {
                Self::JsxIdentifier(v) => v.node_id(),
                Self::JsxMemberExpression(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for JsxMemberExpressionObjectData<B> {}
impl<B> ::core::hash::Hash for JsxMemberExpressionObjectData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::JsxIdentifier(v) => v.hash(state),
            Self::JsxMemberExpression(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for JsxMemberExpressionObjectData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::JsxIdentifier(v) => f.debug_tuple("JsxIdentifier").field(v).finish(),
            Self::JsxMemberExpression(v) => f.debug_tuple("JsxMemberExpression").field(v).finish(),
        }
    }
}
#[repr(C, u8)]
pub enum JsxAttributeNameData<B = Brand<'static>> {
    JsxIdentifier(JsxIdentifier<B>) = NodeKind::JsxIdentifier as u8,
    JsxNamespacedName(JsxNamespacedName<B>) = NodeKind::JsxNamespacedName as u8,
}
impl<B> ::core::clone::Clone for JsxAttributeNameData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for JsxAttributeNameData<B> {}
impl<B> ::core::cmp::PartialEq for JsxAttributeNameData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::JsxIdentifier(v) => v.node_id(),
                Self::JsxNamespacedName(v) => v.node_id(),
            } == match other {
                Self::JsxIdentifier(v) => v.node_id(),
                Self::JsxNamespacedName(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for JsxAttributeNameData<B> {}
impl<B> ::core::hash::Hash for JsxAttributeNameData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::JsxIdentifier(v) => v.hash(state),
            Self::JsxNamespacedName(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for JsxAttributeNameData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::JsxIdentifier(v) => f.debug_tuple("JsxIdentifier").field(v).finish(),
            Self::JsxNamespacedName(v) => f.debug_tuple("JsxNamespacedName").field(v).finish(),
        }
    }
}
#[repr(C, u8)]
pub enum JsxAttributeItemData<B = Brand<'static>> {
    JsxAttribute(JsxAttribute<B>) = NodeKind::JsxAttribute as u8,
    JsxSpreadAttribute(JsxSpreadAttribute<B>) = NodeKind::JsxSpreadAttribute as u8,
}
impl<B> ::core::clone::Clone for JsxAttributeItemData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for JsxAttributeItemData<B> {}
impl<B> ::core::cmp::PartialEq for JsxAttributeItemData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::JsxAttribute(v) => v.node_id(),
                Self::JsxSpreadAttribute(v) => v.node_id(),
            } == match other {
                Self::JsxAttribute(v) => v.node_id(),
                Self::JsxSpreadAttribute(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for JsxAttributeItemData<B> {}
impl<B> ::core::hash::Hash for JsxAttributeItemData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::JsxAttribute(v) => v.hash(state),
            Self::JsxSpreadAttribute(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for JsxAttributeItemData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::JsxAttribute(v) => f.debug_tuple("JsxAttribute").field(v).finish(),
            Self::JsxSpreadAttribute(v) => f.debug_tuple("JsxSpreadAttribute").field(v).finish(),
        }
    }
}
#[repr(C, u8)]
pub enum JsxAttributeValueData<B = Brand<'static>> {
    StringLiteral(StringLiteral<B>) = NodeKind::StringLiteral as u8,
    JsxExpressionContainer(JsxExpressionContainer<B>) = NodeKind::JsxExpressionContainer as u8,
    JsxElement(JsxElement<B>) = NodeKind::JsxElement as u8,
    JsxFragment(JsxFragment<B>) = NodeKind::JsxFragment as u8,
}
impl<B> ::core::clone::Clone for JsxAttributeValueData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for JsxAttributeValueData<B> {}
impl<B> ::core::cmp::PartialEq for JsxAttributeValueData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::StringLiteral(v) => v.node_id(),
                Self::JsxExpressionContainer(v) => v.node_id(),
                Self::JsxElement(v) => v.node_id(),
                Self::JsxFragment(v) => v.node_id(),
            } == match other {
                Self::StringLiteral(v) => v.node_id(),
                Self::JsxExpressionContainer(v) => v.node_id(),
                Self::JsxElement(v) => v.node_id(),
                Self::JsxFragment(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for JsxAttributeValueData<B> {}
impl<B> ::core::hash::Hash for JsxAttributeValueData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::StringLiteral(v) => v.hash(state),
            Self::JsxExpressionContainer(v) => v.hash(state),
            Self::JsxElement(v) => v.hash(state),
            Self::JsxFragment(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for JsxAttributeValueData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::StringLiteral(v) => f.debug_tuple("StringLiteral").field(v).finish(),
            Self::JsxExpressionContainer(v) => {
                f.debug_tuple("JsxExpressionContainer").field(v).finish()
            }
            Self::JsxElement(v) => f.debug_tuple("JsxElement").field(v).finish(),
            Self::JsxFragment(v) => f.debug_tuple("JsxFragment").field(v).finish(),
        }
    }
}
#[repr(C, u32)]
pub enum JsxExpressionData<B = Brand<'static>> {
    Expr(Expr<B>) = 1u32,
    JsxEmptyExpression(JsxEmptyExpression<B>) = 2u32,
}
impl<B> ::core::clone::Clone for JsxExpressionData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for JsxExpressionData<B> {}
impl<B> ::core::cmp::PartialEq for JsxExpressionData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::Expr(v) => v.node_id(),
                Self::JsxEmptyExpression(v) => v.node_id(),
            } == match other {
                Self::Expr(v) => v.node_id(),
                Self::JsxEmptyExpression(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for JsxExpressionData<B> {}
impl<B> ::core::hash::Hash for JsxExpressionData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::Expr(v) => v.hash(state),
            Self::JsxEmptyExpression(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for JsxExpressionData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::Expr(v) => f.debug_tuple("Expr").field(v).finish(),
            Self::JsxEmptyExpression(v) => f.debug_tuple("JsxEmptyExpression").field(v).finish(),
        }
    }
}
#[repr(C, u8)]
pub enum JsxChildData<B = Brand<'static>> {
    JsxText(JsxText<B>) = NodeKind::JsxText as u8,
    JsxExpressionContainer(JsxExpressionContainer<B>) = NodeKind::JsxExpressionContainer as u8,
    JsxSpreadChild(JsxSpreadChild<B>) = NodeKind::JsxSpreadChild as u8,
    JsxElement(JsxElement<B>) = NodeKind::JsxElement as u8,
    JsxFragment(JsxFragment<B>) = NodeKind::JsxFragment as u8,
}
impl<B> ::core::clone::Clone for JsxChildData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for JsxChildData<B> {}
impl<B> ::core::cmp::PartialEq for JsxChildData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && match self {
                Self::JsxText(v) => v.node_id(),
                Self::JsxExpressionContainer(v) => v.node_id(),
                Self::JsxSpreadChild(v) => v.node_id(),
                Self::JsxElement(v) => v.node_id(),
                Self::JsxFragment(v) => v.node_id(),
            } == match other {
                Self::JsxText(v) => v.node_id(),
                Self::JsxExpressionContainer(v) => v.node_id(),
                Self::JsxSpreadChild(v) => v.node_id(),
                Self::JsxElement(v) => v.node_id(),
                Self::JsxFragment(v) => v.node_id(),
            }
    }
}
impl<B> ::core::cmp::Eq for JsxChildData<B> {}
impl<B> ::core::hash::Hash for JsxChildData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        match self {
            Self::JsxText(v) => v.hash(state),
            Self::JsxExpressionContainer(v) => v.hash(state),
            Self::JsxSpreadChild(v) => v.hash(state),
            Self::JsxElement(v) => v.hash(state),
            Self::JsxFragment(v) => v.hash(state),
        }
    }
}
impl<B> ::core::fmt::Debug for JsxChildData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::JsxText(v) => f.debug_tuple("JsxText").field(v).finish(),
            Self::JsxExpressionContainer(v) => {
                f.debug_tuple("JsxExpressionContainer").field(v).finish()
            }
            Self::JsxSpreadChild(v) => f.debug_tuple("JsxSpreadChild").field(v).finish(),
            Self::JsxElement(v) => f.debug_tuple("JsxElement").field(v).finish(),
            Self::JsxFragment(v) => f.debug_tuple("JsxFragment").field(v).finish(),
        }
    }
}
#[repr(C)]
struct AstEnumDataRepr<B> {
    kind: NodeKind,
    node_id: NodeId<B>,
}
/// The typed wrapper for the concrete node stored at a node ID.
#[repr(C, u8)]
pub enum NodeKindData<B = Brand<'static>> {
    Program(Program<B>) = NodeKind::Program as u8,
    Super(Super<B>) = NodeKind::Super as u8,
    ThisExpression(ThisExpression<B>) = NodeKind::ThisExpression as u8,
    StringLiteral(StringLiteral<B>) = NodeKind::StringLiteral as u8,
    NumericLiteral(NumericLiteral<B>) = NodeKind::NumericLiteral as u8,
    BigIntLiteral(BigIntLiteral<B>) = NodeKind::BigIntLiteral as u8,
    BooleanLiteral(BooleanLiteral<B>) = NodeKind::BooleanLiteral as u8,
    NullLiteral(NullLiteral<B>) = NodeKind::NullLiteral as u8,
    RegExpLiteral(RegExpLiteral<B>) = NodeKind::RegExpLiteral as u8,
    TemplateLiteral(TemplateLiteral<B>) = NodeKind::TemplateLiteral as u8,
    TemplateElement(TemplateElement<B>) = NodeKind::TemplateElement as u8,
    IdentifierReference(IdentifierReference<B>) = NodeKind::IdentifierReference as u8,
    PrivateIdentifier(PrivateIdentifier<B>) = NodeKind::PrivateIdentifier as u8,
    BindingIdentifier(BindingIdentifier<B>) = NodeKind::BindingIdentifier as u8,
    IdentifierName(IdentifierName<B>) = NodeKind::IdentifierName as u8,
    LabelIdentifier(LabelIdentifier<B>) = NodeKind::LabelIdentifier as u8,
    AssignmentPattern(AssignmentPattern<B>) = NodeKind::AssignmentPattern as u8,
    BindingRestElement(BindingRestElement<B>) = NodeKind::BindingRestElement as u8,
    ArrayPattern(ArrayPattern<B>) = NodeKind::ArrayPattern as u8,
    ObjectPattern(ObjectPattern<B>) = NodeKind::ObjectPattern as u8,
    BindingProperty(BindingProperty<B>) = NodeKind::BindingProperty as u8,
    BinaryExpression(BinaryExpression<B>) = NodeKind::BinaryExpression as u8,
    LogicalExpression(LogicalExpression<B>) = NodeKind::LogicalExpression as u8,
    ConditionalExpression(ConditionalExpression<B>) = NodeKind::ConditionalExpression as u8,
    UnaryExpression(UnaryExpression<B>) = NodeKind::UnaryExpression as u8,
    UpdateExpression(UpdateExpression<B>) = NodeKind::UpdateExpression as u8,
    AssignmentExpression(AssignmentExpression<B>) = NodeKind::AssignmentExpression as u8,
    VariableDeclaration(VariableDeclaration<B>) = NodeKind::VariableDeclaration as u8,
    VariableDeclarator(VariableDeclarator<B>) = NodeKind::VariableDeclarator as u8,
    IfStatement(IfStatement<B>) = NodeKind::IfStatement as u8,
    SwitchStatement(SwitchStatement<B>) = NodeKind::SwitchStatement as u8,
    SwitchCase(SwitchCase<B>) = NodeKind::SwitchCase as u8,
    ForStatement(ForStatement<B>) = NodeKind::ForStatement as u8,
    ForInStatement(ForInStatement<B>) = NodeKind::ForInStatement as u8,
    ForOfStatement(ForOfStatement<B>) = NodeKind::ForOfStatement as u8,
    TryStatement(TryStatement<B>) = NodeKind::TryStatement as u8,
    CatchClause(CatchClause<B>) = NodeKind::CatchClause as u8,
    BreakStatement(BreakStatement<B>) = NodeKind::BreakStatement as u8,
    ContinueStatement(ContinueStatement<B>) = NodeKind::ContinueStatement as u8,
    LabeledStatement(LabeledStatement<B>) = NodeKind::LabeledStatement as u8,
    ExpressionStatement(ExpressionStatement<B>) = NodeKind::ExpressionStatement as u8,
    ReturnStatement(ReturnStatement<B>) = NodeKind::ReturnStatement as u8,
    ThrowStatement(ThrowStatement<B>) = NodeKind::ThrowStatement as u8,
    DebuggerStatement(DebuggerStatement<B>) = NodeKind::DebuggerStatement as u8,
    EmptyStatement(EmptyStatement<B>) = NodeKind::EmptyStatement as u8,
    Directive(Directive<B>) = NodeKind::Directive as u8,
    Decorator(Decorator<B>) = NodeKind::Decorator as u8,
    Class(Class<B>) = NodeKind::Class as u8,
    ClassBody(ClassBody<B>) = NodeKind::ClassBody as u8,
    MethodDefinition(MethodDefinition<B>) = NodeKind::MethodDefinition as u8,
    PropertyDefinition(PropertyDefinition<B>) = NodeKind::PropertyDefinition as u8,
    StaticBlock(StaticBlock<B>) = NodeKind::StaticBlock as u8,
    Function(Function<B>) = NodeKind::Function as u8,
    FunctionBody(FunctionBody<B>) = NodeKind::FunctionBody as u8,
    BlockStatement(BlockStatement<B>) = NodeKind::BlockStatement as u8,
    WhileStatement(WhileStatement<B>) = NodeKind::WhileStatement as u8,
    DoWhileStatement(DoWhileStatement<B>) = NodeKind::DoWhileStatement as u8,
    WithStatement(WithStatement<B>) = NodeKind::WithStatement as u8,
    FormalParameters(FormalParameters<B>) = NodeKind::FormalParameters as u8,
    FormalParameter(FormalParameter<B>) = NodeKind::FormalParameter as u8,
    FormalParameterRest(FormalParameterRest<B>) = NodeKind::FormalParameterRest as u8,
    ArrayExpression(ArrayExpression<B>) = NodeKind::ArrayExpression as u8,
    ObjectExpression(ObjectExpression<B>) = NodeKind::ObjectExpression as u8,
    SpreadElement(SpreadElement<B>) = NodeKind::SpreadElement as u8,
    ObjectProperty(ObjectProperty<B>) = NodeKind::ObjectProperty as u8,
    ParenthesizedExpression(ParenthesizedExpression<B>) = NodeKind::ParenthesizedExpression as u8,
    ArrowFunctionExpression(ArrowFunctionExpression<B>) = NodeKind::ArrowFunctionExpression as u8,
    SequenceExpression(SequenceExpression<B>) = NodeKind::SequenceExpression as u8,
    MemberExpression(MemberExpression<B>) = NodeKind::MemberExpression as u8,
    CallExpression(CallExpression<B>) = NodeKind::CallExpression as u8,
    ChainExpression(ChainExpression<B>) = NodeKind::ChainExpression as u8,
    TaggedTemplateExpression(TaggedTemplateExpression<B>) =
        NodeKind::TaggedTemplateExpression as u8,
    NewExpression(NewExpression<B>) = NodeKind::NewExpression as u8,
    AwaitExpression(AwaitExpression<B>) = NodeKind::AwaitExpression as u8,
    YieldExpression(YieldExpression<B>) = NodeKind::YieldExpression as u8,
    MetaProperty(MetaProperty<B>) = NodeKind::MetaProperty as u8,
    ImportExpression(ImportExpression<B>) = NodeKind::ImportExpression as u8,
    ImportDeclaration(ImportDeclaration<B>) = NodeKind::ImportDeclaration as u8,
    ImportSpecifier(ImportSpecifier<B>) = NodeKind::ImportSpecifier as u8,
    ImportDefaultSpecifier(ImportDefaultSpecifier<B>) = NodeKind::ImportDefaultSpecifier as u8,
    ImportNamespaceSpecifier(ImportNamespaceSpecifier<B>) =
        NodeKind::ImportNamespaceSpecifier as u8,
    ImportAttribute(ImportAttribute<B>) = NodeKind::ImportAttribute as u8,
    ExportNamedDeclaration(ExportNamedDeclaration<B>) = NodeKind::ExportNamedDeclaration as u8,
    ExportDefaultDeclaration(ExportDefaultDeclaration<B>) =
        NodeKind::ExportDefaultDeclaration as u8,
    ExportAllDeclaration(ExportAllDeclaration<B>) = NodeKind::ExportAllDeclaration as u8,
    ExportSpecifier(ExportSpecifier<B>) = NodeKind::ExportSpecifier as u8,
    Hashbang(Hashbang<B>) = NodeKind::Hashbang as u8,
    TsFunction(TsFunction<B>) = NodeKind::TsFunction as u8,
    TsMethodDefinition(TsMethodDefinition<B>) = NodeKind::TsMethodDefinition as u8,
    TsTypeAnnotation(TsTypeAnnotation<B>) = NodeKind::TsTypeAnnotation as u8,
    TsAnyKeyword(TsAnyKeyword<B>) = NodeKind::TsAnyKeyword as u8,
    TsUnknownKeyword(TsUnknownKeyword<B>) = NodeKind::TsUnknownKeyword as u8,
    TsNeverKeyword(TsNeverKeyword<B>) = NodeKind::TsNeverKeyword as u8,
    TsVoidKeyword(TsVoidKeyword<B>) = NodeKind::TsVoidKeyword as u8,
    TsNullKeyword(TsNullKeyword<B>) = NodeKind::TsNullKeyword as u8,
    TsUndefinedKeyword(TsUndefinedKeyword<B>) = NodeKind::TsUndefinedKeyword as u8,
    TsStringKeyword(TsStringKeyword<B>) = NodeKind::TsStringKeyword as u8,
    TsNumberKeyword(TsNumberKeyword<B>) = NodeKind::TsNumberKeyword as u8,
    TsBigIntKeyword(TsBigIntKeyword<B>) = NodeKind::TsBigIntKeyword as u8,
    TsBooleanKeyword(TsBooleanKeyword<B>) = NodeKind::TsBooleanKeyword as u8,
    TsSymbolKeyword(TsSymbolKeyword<B>) = NodeKind::TsSymbolKeyword as u8,
    TsObjectKeyword(TsObjectKeyword<B>) = NodeKind::TsObjectKeyword as u8,
    TsIntrinsicKeyword(TsIntrinsicKeyword<B>) = NodeKind::TsIntrinsicKeyword as u8,
    TsThisType(TsThisType<B>) = NodeKind::TsThisType as u8,
    TsTypeReference(TsTypeReference<B>) = NodeKind::TsTypeReference as u8,
    TsQualifiedName(TsQualifiedName<B>) = NodeKind::TsQualifiedName as u8,
    TsTypeQuery(TsTypeQuery<B>) = NodeKind::TsTypeQuery as u8,
    TsImportType(TsImportType<B>) = NodeKind::TsImportType as u8,
    TsTypeParameter(TsTypeParameter<B>) = NodeKind::TsTypeParameter as u8,
    TsTypeParameterDeclaration(TsTypeParameterDeclaration<B>) =
        NodeKind::TsTypeParameterDeclaration as u8,
    TsTypeParameterInstantiation(TsTypeParameterInstantiation<B>) =
        NodeKind::TsTypeParameterInstantiation as u8,
    TsLiteralType(TsLiteralType<B>) = NodeKind::TsLiteralType as u8,
    TsTemplateLiteralType(TsTemplateLiteralType<B>) = NodeKind::TsTemplateLiteralType as u8,
    TsArrayType(TsArrayType<B>) = NodeKind::TsArrayType as u8,
    TsIndexedAccessType(TsIndexedAccessType<B>) = NodeKind::TsIndexedAccessType as u8,
    TsTupleType(TsTupleType<B>) = NodeKind::TsTupleType as u8,
    TsNamedTupleMember(TsNamedTupleMember<B>) = NodeKind::TsNamedTupleMember as u8,
    TsOptionalType(TsOptionalType<B>) = NodeKind::TsOptionalType as u8,
    TsRestType(TsRestType<B>) = NodeKind::TsRestType as u8,
    TsJsDocNullableType(TsJsDocNullableType<B>) = NodeKind::TsJsDocNullableType as u8,
    TsJsDocNonNullableType(TsJsDocNonNullableType<B>) = NodeKind::TsJsDocNonNullableType as u8,
    TsJsDocUnknownType(TsJsDocUnknownType<B>) = NodeKind::TsJsDocUnknownType as u8,
    TsUnionType(TsUnionType<B>) = NodeKind::TsUnionType as u8,
    TsIntersectionType(TsIntersectionType<B>) = NodeKind::TsIntersectionType as u8,
    TsConditionalType(TsConditionalType<B>) = NodeKind::TsConditionalType as u8,
    TsInferType(TsInferType<B>) = NodeKind::TsInferType as u8,
    TsTypeOperator(TsTypeOperator<B>) = NodeKind::TsTypeOperator as u8,
    TsParenthesizedType(TsParenthesizedType<B>) = NodeKind::TsParenthesizedType as u8,
    TsFunctionType(TsFunctionType<B>) = NodeKind::TsFunctionType as u8,
    TsConstructorType(TsConstructorType<B>) = NodeKind::TsConstructorType as u8,
    TsTypePredicate(TsTypePredicate<B>) = NodeKind::TsTypePredicate as u8,
    TsTypeLiteral(TsTypeLiteral<B>) = NodeKind::TsTypeLiteral as u8,
    TsMappedType(TsMappedType<B>) = NodeKind::TsMappedType as u8,
    TsPropertySignature(TsPropertySignature<B>) = NodeKind::TsPropertySignature as u8,
    TsMethodSignature(TsMethodSignature<B>) = NodeKind::TsMethodSignature as u8,
    TsCallSignatureDeclaration(TsCallSignatureDeclaration<B>) =
        NodeKind::TsCallSignatureDeclaration as u8,
    TsConstructSignatureDeclaration(TsConstructSignatureDeclaration<B>) =
        NodeKind::TsConstructSignatureDeclaration as u8,
    TsIndexSignature(TsIndexSignature<B>) = NodeKind::TsIndexSignature as u8,
    TsTypeAliasDeclaration(TsTypeAliasDeclaration<B>) = NodeKind::TsTypeAliasDeclaration as u8,
    TsInterfaceDeclaration(TsInterfaceDeclaration<B>) = NodeKind::TsInterfaceDeclaration as u8,
    TsInterfaceBody(TsInterfaceBody<B>) = NodeKind::TsInterfaceBody as u8,
    TsInterfaceHeritage(TsInterfaceHeritage<B>) = NodeKind::TsInterfaceHeritage as u8,
    TsClassImplements(TsClassImplements<B>) = NodeKind::TsClassImplements as u8,
    TsEnumDeclaration(TsEnumDeclaration<B>) = NodeKind::TsEnumDeclaration as u8,
    TsEnumBody(TsEnumBody<B>) = NodeKind::TsEnumBody as u8,
    TsEnumMember(TsEnumMember<B>) = NodeKind::TsEnumMember as u8,
    TsModuleDeclaration(TsModuleDeclaration<B>) = NodeKind::TsModuleDeclaration as u8,
    TsModuleBlock(TsModuleBlock<B>) = NodeKind::TsModuleBlock as u8,
    TsGlobalDeclaration(TsGlobalDeclaration<B>) = NodeKind::TsGlobalDeclaration as u8,
    TsParameterProperty(TsParameterProperty<B>) = NodeKind::TsParameterProperty as u8,
    TsThisParameter(TsThisParameter<B>) = NodeKind::TsThisParameter as u8,
    TsAsExpression(TsAsExpression<B>) = NodeKind::TsAsExpression as u8,
    TsSatisfiesExpression(TsSatisfiesExpression<B>) = NodeKind::TsSatisfiesExpression as u8,
    TsTypeAssertion(TsTypeAssertion<B>) = NodeKind::TsTypeAssertion as u8,
    TsNonNullExpression(TsNonNullExpression<B>) = NodeKind::TsNonNullExpression as u8,
    TsInstantiationExpression(TsInstantiationExpression<B>) =
        NodeKind::TsInstantiationExpression as u8,
    TsExportAssignment(TsExportAssignment<B>) = NodeKind::TsExportAssignment as u8,
    TsNamespaceExportDeclaration(TsNamespaceExportDeclaration<B>) =
        NodeKind::TsNamespaceExportDeclaration as u8,
    TsImportEqualsDeclaration(TsImportEqualsDeclaration<B>) =
        NodeKind::TsImportEqualsDeclaration as u8,
    TsExternalModuleReference(TsExternalModuleReference<B>) =
        NodeKind::TsExternalModuleReference as u8,
    TsIndexSignatureParameter(TsIndexSignatureParameter<B>) =
        NodeKind::TsIndexSignatureParameter as u8,
    JsxElement(JsxElement<B>) = NodeKind::JsxElement as u8,
    JsxOpeningElement(JsxOpeningElement<B>) = NodeKind::JsxOpeningElement as u8,
    JsxClosingElement(JsxClosingElement<B>) = NodeKind::JsxClosingElement as u8,
    JsxFragment(JsxFragment<B>) = NodeKind::JsxFragment as u8,
    JsxOpeningFragment(JsxOpeningFragment<B>) = NodeKind::JsxOpeningFragment as u8,
    JsxClosingFragment(JsxClosingFragment<B>) = NodeKind::JsxClosingFragment as u8,
    JsxIdentifier(JsxIdentifier<B>) = NodeKind::JsxIdentifier as u8,
    JsxNamespacedName(JsxNamespacedName<B>) = NodeKind::JsxNamespacedName as u8,
    JsxMemberExpression(JsxMemberExpression<B>) = NodeKind::JsxMemberExpression as u8,
    JsxAttribute(JsxAttribute<B>) = NodeKind::JsxAttribute as u8,
    JsxSpreadAttribute(JsxSpreadAttribute<B>) = NodeKind::JsxSpreadAttribute as u8,
    JsxExpressionContainer(JsxExpressionContainer<B>) = NodeKind::JsxExpressionContainer as u8,
    JsxEmptyExpression(JsxEmptyExpression<B>) = NodeKind::JsxEmptyExpression as u8,
    JsxText(JsxText<B>) = NodeKind::JsxText as u8,
    JsxSpreadChild(JsxSpreadChild<B>) = NodeKind::JsxSpreadChild as u8,
}
impl<B> ::core::clone::Clone for NodeKindData<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}
impl<B> ::core::marker::Copy for NodeKindData<B> {}
impl<B> ::core::cmp::PartialEq for NodeKindData<B> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
            && self.node_id() == other.node_id()
    }
}
impl<B> ::core::cmp::Eq for NodeKindData<B> {}
impl<B> ::core::hash::Hash for NodeKindData<B> {
    #[inline]
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::mem::discriminant(self).hash(state);
        self.node_id().hash(state);
    }
}
impl<B> ::core::fmt::Debug for NodeKindData<B> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::Program(v) => f.debug_tuple("Program").field(v).finish(),
            Self::Super(v) => f.debug_tuple("Super").field(v).finish(),
            Self::ThisExpression(v) => f.debug_tuple("ThisExpression").field(v).finish(),
            Self::StringLiteral(v) => f.debug_tuple("StringLiteral").field(v).finish(),
            Self::NumericLiteral(v) => f.debug_tuple("NumericLiteral").field(v).finish(),
            Self::BigIntLiteral(v) => f.debug_tuple("BigIntLiteral").field(v).finish(),
            Self::BooleanLiteral(v) => f.debug_tuple("BooleanLiteral").field(v).finish(),
            Self::NullLiteral(v) => f.debug_tuple("NullLiteral").field(v).finish(),
            Self::RegExpLiteral(v) => f.debug_tuple("RegExpLiteral").field(v).finish(),
            Self::TemplateLiteral(v) => f.debug_tuple("TemplateLiteral").field(v).finish(),
            Self::TemplateElement(v) => f.debug_tuple("TemplateElement").field(v).finish(),
            Self::IdentifierReference(v) => f.debug_tuple("IdentifierReference").field(v).finish(),
            Self::PrivateIdentifier(v) => f.debug_tuple("PrivateIdentifier").field(v).finish(),
            Self::BindingIdentifier(v) => f.debug_tuple("BindingIdentifier").field(v).finish(),
            Self::IdentifierName(v) => f.debug_tuple("IdentifierName").field(v).finish(),
            Self::LabelIdentifier(v) => f.debug_tuple("LabelIdentifier").field(v).finish(),
            Self::AssignmentPattern(v) => f.debug_tuple("AssignmentPattern").field(v).finish(),
            Self::BindingRestElement(v) => f.debug_tuple("BindingRestElement").field(v).finish(),
            Self::ArrayPattern(v) => f.debug_tuple("ArrayPattern").field(v).finish(),
            Self::ObjectPattern(v) => f.debug_tuple("ObjectPattern").field(v).finish(),
            Self::BindingProperty(v) => f.debug_tuple("BindingProperty").field(v).finish(),
            Self::BinaryExpression(v) => f.debug_tuple("BinaryExpression").field(v).finish(),
            Self::LogicalExpression(v) => f.debug_tuple("LogicalExpression").field(v).finish(),
            Self::ConditionalExpression(v) => {
                f.debug_tuple("ConditionalExpression").field(v).finish()
            }
            Self::UnaryExpression(v) => f.debug_tuple("UnaryExpression").field(v).finish(),
            Self::UpdateExpression(v) => f.debug_tuple("UpdateExpression").field(v).finish(),
            Self::AssignmentExpression(v) => {
                f.debug_tuple("AssignmentExpression").field(v).finish()
            }
            Self::VariableDeclaration(v) => f.debug_tuple("VariableDeclaration").field(v).finish(),
            Self::VariableDeclarator(v) => f.debug_tuple("VariableDeclarator").field(v).finish(),
            Self::IfStatement(v) => f.debug_tuple("IfStatement").field(v).finish(),
            Self::SwitchStatement(v) => f.debug_tuple("SwitchStatement").field(v).finish(),
            Self::SwitchCase(v) => f.debug_tuple("SwitchCase").field(v).finish(),
            Self::ForStatement(v) => f.debug_tuple("ForStatement").field(v).finish(),
            Self::ForInStatement(v) => f.debug_tuple("ForInStatement").field(v).finish(),
            Self::ForOfStatement(v) => f.debug_tuple("ForOfStatement").field(v).finish(),
            Self::TryStatement(v) => f.debug_tuple("TryStatement").field(v).finish(),
            Self::CatchClause(v) => f.debug_tuple("CatchClause").field(v).finish(),
            Self::BreakStatement(v) => f.debug_tuple("BreakStatement").field(v).finish(),
            Self::ContinueStatement(v) => f.debug_tuple("ContinueStatement").field(v).finish(),
            Self::LabeledStatement(v) => f.debug_tuple("LabeledStatement").field(v).finish(),
            Self::ExpressionStatement(v) => f.debug_tuple("ExpressionStatement").field(v).finish(),
            Self::ReturnStatement(v) => f.debug_tuple("ReturnStatement").field(v).finish(),
            Self::ThrowStatement(v) => f.debug_tuple("ThrowStatement").field(v).finish(),
            Self::DebuggerStatement(v) => f.debug_tuple("DebuggerStatement").field(v).finish(),
            Self::EmptyStatement(v) => f.debug_tuple("EmptyStatement").field(v).finish(),
            Self::Directive(v) => f.debug_tuple("Directive").field(v).finish(),
            Self::Decorator(v) => f.debug_tuple("Decorator").field(v).finish(),
            Self::Class(v) => f.debug_tuple("Class").field(v).finish(),
            Self::ClassBody(v) => f.debug_tuple("ClassBody").field(v).finish(),
            Self::MethodDefinition(v) => f.debug_tuple("MethodDefinition").field(v).finish(),
            Self::PropertyDefinition(v) => f.debug_tuple("PropertyDefinition").field(v).finish(),
            Self::StaticBlock(v) => f.debug_tuple("StaticBlock").field(v).finish(),
            Self::Function(v) => f.debug_tuple("Function").field(v).finish(),
            Self::FunctionBody(v) => f.debug_tuple("FunctionBody").field(v).finish(),
            Self::BlockStatement(v) => f.debug_tuple("BlockStatement").field(v).finish(),
            Self::WhileStatement(v) => f.debug_tuple("WhileStatement").field(v).finish(),
            Self::DoWhileStatement(v) => f.debug_tuple("DoWhileStatement").field(v).finish(),
            Self::WithStatement(v) => f.debug_tuple("WithStatement").field(v).finish(),
            Self::FormalParameters(v) => f.debug_tuple("FormalParameters").field(v).finish(),
            Self::FormalParameter(v) => f.debug_tuple("FormalParameter").field(v).finish(),
            Self::FormalParameterRest(v) => f.debug_tuple("FormalParameterRest").field(v).finish(),
            Self::ArrayExpression(v) => f.debug_tuple("ArrayExpression").field(v).finish(),
            Self::ObjectExpression(v) => f.debug_tuple("ObjectExpression").field(v).finish(),
            Self::SpreadElement(v) => f.debug_tuple("SpreadElement").field(v).finish(),
            Self::ObjectProperty(v) => f.debug_tuple("ObjectProperty").field(v).finish(),
            Self::ParenthesizedExpression(v) => {
                f.debug_tuple("ParenthesizedExpression").field(v).finish()
            }
            Self::ArrowFunctionExpression(v) => {
                f.debug_tuple("ArrowFunctionExpression").field(v).finish()
            }
            Self::SequenceExpression(v) => f.debug_tuple("SequenceExpression").field(v).finish(),
            Self::MemberExpression(v) => f.debug_tuple("MemberExpression").field(v).finish(),
            Self::CallExpression(v) => f.debug_tuple("CallExpression").field(v).finish(),
            Self::ChainExpression(v) => f.debug_tuple("ChainExpression").field(v).finish(),
            Self::TaggedTemplateExpression(v) => {
                f.debug_tuple("TaggedTemplateExpression").field(v).finish()
            }
            Self::NewExpression(v) => f.debug_tuple("NewExpression").field(v).finish(),
            Self::AwaitExpression(v) => f.debug_tuple("AwaitExpression").field(v).finish(),
            Self::YieldExpression(v) => f.debug_tuple("YieldExpression").field(v).finish(),
            Self::MetaProperty(v) => f.debug_tuple("MetaProperty").field(v).finish(),
            Self::ImportExpression(v) => f.debug_tuple("ImportExpression").field(v).finish(),
            Self::ImportDeclaration(v) => f.debug_tuple("ImportDeclaration").field(v).finish(),
            Self::ImportSpecifier(v) => f.debug_tuple("ImportSpecifier").field(v).finish(),
            Self::ImportDefaultSpecifier(v) => {
                f.debug_tuple("ImportDefaultSpecifier").field(v).finish()
            }
            Self::ImportNamespaceSpecifier(v) => {
                f.debug_tuple("ImportNamespaceSpecifier").field(v).finish()
            }
            Self::ImportAttribute(v) => f.debug_tuple("ImportAttribute").field(v).finish(),
            Self::ExportNamedDeclaration(v) => {
                f.debug_tuple("ExportNamedDeclaration").field(v).finish()
            }
            Self::ExportDefaultDeclaration(v) => {
                f.debug_tuple("ExportDefaultDeclaration").field(v).finish()
            }
            Self::ExportAllDeclaration(v) => {
                f.debug_tuple("ExportAllDeclaration").field(v).finish()
            }
            Self::ExportSpecifier(v) => f.debug_tuple("ExportSpecifier").field(v).finish(),
            Self::Hashbang(v) => f.debug_tuple("Hashbang").field(v).finish(),
            Self::TsFunction(v) => f.debug_tuple("TsFunction").field(v).finish(),
            Self::TsMethodDefinition(v) => f.debug_tuple("TsMethodDefinition").field(v).finish(),
            Self::TsTypeAnnotation(v) => f.debug_tuple("TsTypeAnnotation").field(v).finish(),
            Self::TsAnyKeyword(v) => f.debug_tuple("TsAnyKeyword").field(v).finish(),
            Self::TsUnknownKeyword(v) => f.debug_tuple("TsUnknownKeyword").field(v).finish(),
            Self::TsNeverKeyword(v) => f.debug_tuple("TsNeverKeyword").field(v).finish(),
            Self::TsVoidKeyword(v) => f.debug_tuple("TsVoidKeyword").field(v).finish(),
            Self::TsNullKeyword(v) => f.debug_tuple("TsNullKeyword").field(v).finish(),
            Self::TsUndefinedKeyword(v) => f.debug_tuple("TsUndefinedKeyword").field(v).finish(),
            Self::TsStringKeyword(v) => f.debug_tuple("TsStringKeyword").field(v).finish(),
            Self::TsNumberKeyword(v) => f.debug_tuple("TsNumberKeyword").field(v).finish(),
            Self::TsBigIntKeyword(v) => f.debug_tuple("TsBigIntKeyword").field(v).finish(),
            Self::TsBooleanKeyword(v) => f.debug_tuple("TsBooleanKeyword").field(v).finish(),
            Self::TsSymbolKeyword(v) => f.debug_tuple("TsSymbolKeyword").field(v).finish(),
            Self::TsObjectKeyword(v) => f.debug_tuple("TsObjectKeyword").field(v).finish(),
            Self::TsIntrinsicKeyword(v) => f.debug_tuple("TsIntrinsicKeyword").field(v).finish(),
            Self::TsThisType(v) => f.debug_tuple("TsThisType").field(v).finish(),
            Self::TsTypeReference(v) => f.debug_tuple("TsTypeReference").field(v).finish(),
            Self::TsQualifiedName(v) => f.debug_tuple("TsQualifiedName").field(v).finish(),
            Self::TsTypeQuery(v) => f.debug_tuple("TsTypeQuery").field(v).finish(),
            Self::TsImportType(v) => f.debug_tuple("TsImportType").field(v).finish(),
            Self::TsTypeParameter(v) => f.debug_tuple("TsTypeParameter").field(v).finish(),
            Self::TsTypeParameterDeclaration(v) => f
                .debug_tuple("TsTypeParameterDeclaration")
                .field(v)
                .finish(),
            Self::TsTypeParameterInstantiation(v) => f
                .debug_tuple("TsTypeParameterInstantiation")
                .field(v)
                .finish(),
            Self::TsLiteralType(v) => f.debug_tuple("TsLiteralType").field(v).finish(),
            Self::TsTemplateLiteralType(v) => {
                f.debug_tuple("TsTemplateLiteralType").field(v).finish()
            }
            Self::TsArrayType(v) => f.debug_tuple("TsArrayType").field(v).finish(),
            Self::TsIndexedAccessType(v) => f.debug_tuple("TsIndexedAccessType").field(v).finish(),
            Self::TsTupleType(v) => f.debug_tuple("TsTupleType").field(v).finish(),
            Self::TsNamedTupleMember(v) => f.debug_tuple("TsNamedTupleMember").field(v).finish(),
            Self::TsOptionalType(v) => f.debug_tuple("TsOptionalType").field(v).finish(),
            Self::TsRestType(v) => f.debug_tuple("TsRestType").field(v).finish(),
            Self::TsJsDocNullableType(v) => f.debug_tuple("TsJsDocNullableType").field(v).finish(),
            Self::TsJsDocNonNullableType(v) => {
                f.debug_tuple("TsJsDocNonNullableType").field(v).finish()
            }
            Self::TsJsDocUnknownType(v) => f.debug_tuple("TsJsDocUnknownType").field(v).finish(),
            Self::TsUnionType(v) => f.debug_tuple("TsUnionType").field(v).finish(),
            Self::TsIntersectionType(v) => f.debug_tuple("TsIntersectionType").field(v).finish(),
            Self::TsConditionalType(v) => f.debug_tuple("TsConditionalType").field(v).finish(),
            Self::TsInferType(v) => f.debug_tuple("TsInferType").field(v).finish(),
            Self::TsTypeOperator(v) => f.debug_tuple("TsTypeOperator").field(v).finish(),
            Self::TsParenthesizedType(v) => f.debug_tuple("TsParenthesizedType").field(v).finish(),
            Self::TsFunctionType(v) => f.debug_tuple("TsFunctionType").field(v).finish(),
            Self::TsConstructorType(v) => f.debug_tuple("TsConstructorType").field(v).finish(),
            Self::TsTypePredicate(v) => f.debug_tuple("TsTypePredicate").field(v).finish(),
            Self::TsTypeLiteral(v) => f.debug_tuple("TsTypeLiteral").field(v).finish(),
            Self::TsMappedType(v) => f.debug_tuple("TsMappedType").field(v).finish(),
            Self::TsPropertySignature(v) => f.debug_tuple("TsPropertySignature").field(v).finish(),
            Self::TsMethodSignature(v) => f.debug_tuple("TsMethodSignature").field(v).finish(),
            Self::TsCallSignatureDeclaration(v) => f
                .debug_tuple("TsCallSignatureDeclaration")
                .field(v)
                .finish(),
            Self::TsConstructSignatureDeclaration(v) => f
                .debug_tuple("TsConstructSignatureDeclaration")
                .field(v)
                .finish(),
            Self::TsIndexSignature(v) => f.debug_tuple("TsIndexSignature").field(v).finish(),
            Self::TsTypeAliasDeclaration(v) => {
                f.debug_tuple("TsTypeAliasDeclaration").field(v).finish()
            }
            Self::TsInterfaceDeclaration(v) => {
                f.debug_tuple("TsInterfaceDeclaration").field(v).finish()
            }
            Self::TsInterfaceBody(v) => f.debug_tuple("TsInterfaceBody").field(v).finish(),
            Self::TsInterfaceHeritage(v) => f.debug_tuple("TsInterfaceHeritage").field(v).finish(),
            Self::TsClassImplements(v) => f.debug_tuple("TsClassImplements").field(v).finish(),
            Self::TsEnumDeclaration(v) => f.debug_tuple("TsEnumDeclaration").field(v).finish(),
            Self::TsEnumBody(v) => f.debug_tuple("TsEnumBody").field(v).finish(),
            Self::TsEnumMember(v) => f.debug_tuple("TsEnumMember").field(v).finish(),
            Self::TsModuleDeclaration(v) => f.debug_tuple("TsModuleDeclaration").field(v).finish(),
            Self::TsModuleBlock(v) => f.debug_tuple("TsModuleBlock").field(v).finish(),
            Self::TsGlobalDeclaration(v) => f.debug_tuple("TsGlobalDeclaration").field(v).finish(),
            Self::TsParameterProperty(v) => f.debug_tuple("TsParameterProperty").field(v).finish(),
            Self::TsThisParameter(v) => f.debug_tuple("TsThisParameter").field(v).finish(),
            Self::TsAsExpression(v) => f.debug_tuple("TsAsExpression").field(v).finish(),
            Self::TsSatisfiesExpression(v) => {
                f.debug_tuple("TsSatisfiesExpression").field(v).finish()
            }
            Self::TsTypeAssertion(v) => f.debug_tuple("TsTypeAssertion").field(v).finish(),
            Self::TsNonNullExpression(v) => f.debug_tuple("TsNonNullExpression").field(v).finish(),
            Self::TsInstantiationExpression(v) => {
                f.debug_tuple("TsInstantiationExpression").field(v).finish()
            }
            Self::TsExportAssignment(v) => f.debug_tuple("TsExportAssignment").field(v).finish(),
            Self::TsNamespaceExportDeclaration(v) => f
                .debug_tuple("TsNamespaceExportDeclaration")
                .field(v)
                .finish(),
            Self::TsImportEqualsDeclaration(v) => {
                f.debug_tuple("TsImportEqualsDeclaration").field(v).finish()
            }
            Self::TsExternalModuleReference(v) => {
                f.debug_tuple("TsExternalModuleReference").field(v).finish()
            }
            Self::TsIndexSignatureParameter(v) => {
                f.debug_tuple("TsIndexSignatureParameter").field(v).finish()
            }
            Self::JsxElement(v) => f.debug_tuple("JsxElement").field(v).finish(),
            Self::JsxOpeningElement(v) => f.debug_tuple("JsxOpeningElement").field(v).finish(),
            Self::JsxClosingElement(v) => f.debug_tuple("JsxClosingElement").field(v).finish(),
            Self::JsxFragment(v) => f.debug_tuple("JsxFragment").field(v).finish(),
            Self::JsxOpeningFragment(v) => f.debug_tuple("JsxOpeningFragment").field(v).finish(),
            Self::JsxClosingFragment(v) => f.debug_tuple("JsxClosingFragment").field(v).finish(),
            Self::JsxIdentifier(v) => f.debug_tuple("JsxIdentifier").field(v).finish(),
            Self::JsxNamespacedName(v) => f.debug_tuple("JsxNamespacedName").field(v).finish(),
            Self::JsxMemberExpression(v) => f.debug_tuple("JsxMemberExpression").field(v).finish(),
            Self::JsxAttribute(v) => f.debug_tuple("JsxAttribute").field(v).finish(),
            Self::JsxSpreadAttribute(v) => f.debug_tuple("JsxSpreadAttribute").field(v).finish(),
            Self::JsxExpressionContainer(v) => {
                f.debug_tuple("JsxExpressionContainer").field(v).finish()
            }
            Self::JsxEmptyExpression(v) => f.debug_tuple("JsxEmptyExpression").field(v).finish(),
            Self::JsxText(v) => f.debug_tuple("JsxText").field(v).finish(),
            Self::JsxSpreadChild(v) => f.debug_tuple("JsxSpreadChild").field(v).finish(),
        }
    }
}
const _: () = {
    assert!(
        std::mem::size_of::<NodeKindData>()
            == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<NodeKindData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<DeclData>() == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<DeclData>() == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<ExprData>() == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<ExprData>() == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<SimpleAssignmentTargetData>()
            == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<SimpleAssignmentTargetData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<ModuleExportNameData>()
            == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<ModuleExportNameData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<ObjectPropertyKindData>()
            == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<ObjectPropertyKindData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<FormalParameterItemData>()
            == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<FormalParameterItemData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<FormalParameterPatternData>()
            == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<FormalParameterPatternData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<ClassElementData>()
            == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<ClassElementData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<ImportDeclarationSpecifierData>()
            == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<ImportDeclarationSpecifierData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<TsTypeData>() == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<TsTypeData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<TsTypeNameData>()
            == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<TsTypeNameData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<TsQualifiedNameLeftData>()
            == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<TsQualifiedNameLeftData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<TsImportTypeQualifierData>()
            == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<TsImportTypeQualifierData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<TsLiteralData>()
            == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<TsLiteralData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<TsTypeElementData>()
            == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<TsTypeElementData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<TsTypePredicateNameData>()
            == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<TsTypePredicateNameData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<TsEnumMemberNameData>()
            == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<TsEnumMemberNameData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<TsModuleNameData>()
            == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<TsModuleNameData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<TsModuleBodyData>()
            == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<TsModuleBodyData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<JsxElementNameData>()
            == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<JsxElementNameData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<JsxMemberExpressionObjectData>()
            == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<JsxMemberExpressionObjectData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<JsxAttributeNameData>()
            == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<JsxAttributeNameData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<JsxAttributeItemData>()
            == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<JsxAttributeItemData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<JsxAttributeValueData>()
            == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<JsxAttributeValueData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::size_of::<JsxChildData>()
            == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>()
    );
    assert!(
        std::mem::align_of::<JsxChildData>()
            == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>()
    );
};
impl<B> NodeKindData<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        unsafe {
            (&raw const self)
                .cast::<AstEnumDataRepr<B>>()
                .read()
                .node_id
        }
    }
    #[inline]
    pub fn kind(self) -> NodeKind {
        unsafe { (&raw const self).cast::<AstEnumDataRepr<B>>().read().kind }
    }
    #[inline]
    pub(crate) unsafe fn from_raw_parts(kind: NodeKind, node_id: NodeId<B>) -> Self {
        let repr = AstEnumDataRepr { kind, node_id };
        unsafe { (&raw const repr).cast::<NodeKindData<B>>().read() }
    }
}
impl<B> From<NodeKindData<B>> for NodeId<B> {
    #[inline]
    fn from(node: NodeKindData<B>) -> Self {
        node.node_id()
    }
}
impl<B> Program<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<Program<B>> for NodeId<B> {
    #[inline]
    fn from(node: Program<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for Program<B> {}
impl<B> AstNode<B> for Program<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for Program<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for Program<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> Stmt<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<Stmt<B>> for NodeId<B> {
    #[inline]
    fn from(node: Stmt<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for Stmt<B> {}
impl<B> AstNode<B> for Stmt<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for Stmt<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for Stmt<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> Stmt<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn BlockStatement(node: BlockStatement<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn BreakStatement(node: BreakStatement<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ContinueStatement(node: ContinueStatement<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn DebuggerStatement(node: DebuggerStatement<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn DoWhileStatement(node: DoWhileStatement<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn EmptyStatement(node: EmptyStatement<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ExpressionStatement(node: ExpressionStatement<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ForInStatement(node: ForInStatement<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ForOfStatement(node: ForOfStatement<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ForStatement(node: ForStatement<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn IfStatement(node: IfStatement<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn LabeledStatement(node: LabeledStatement<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ReturnStatement(node: ReturnStatement<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn SwitchStatement(node: SwitchStatement<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ThrowStatement(node: ThrowStatement<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TryStatement(node: TryStatement<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn WhileStatement(node: WhileStatement<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn WithStatement(node: WithStatement<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn Declaration(node: Decl<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ImportDeclaration(node: ImportDeclaration<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ExportNamedDeclaration(node: ExportNamedDeclaration<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ExportDefaultDeclaration(node: ExportDefaultDeclaration<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ExportAllDeclaration(node: ExportAllDeclaration<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsExportAssignment(node: TsExportAssignment<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsNamespaceExportDeclaration(node: TsNamespaceExportDeclaration<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> Decl<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<Decl<B>> for NodeId<B> {
    #[inline]
    fn from(node: Decl<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for Decl<B> {}
impl<B> AstNode<B> for Decl<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for Decl<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for Decl<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> Decl<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn VariableDeclaration(node: VariableDeclaration<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn Function(node: Function<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn Class(node: Class<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsFunction(node: TsFunction<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsTypeAliasDeclaration(node: TsTypeAliasDeclaration<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsInterfaceDeclaration(node: TsInterfaceDeclaration<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsEnumDeclaration(node: TsEnumDeclaration<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsModuleDeclaration(node: TsModuleDeclaration<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsGlobalDeclaration(node: TsGlobalDeclaration<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsImportEqualsDeclaration(node: TsImportEqualsDeclaration<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> Expr<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<Expr<B>> for NodeId<B> {
    #[inline]
    fn from(node: Expr<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for Expr<B> {}
impl<B> AstNode<B> for Expr<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for Expr<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for Expr<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> Expr<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn IdentifierReference(node: IdentifierReference<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ThisExpression(node: ThisExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn Super(node: Super<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn MetaProperty(node: MetaProperty<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn StringLiteral(node: StringLiteral<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn NumericLiteral(node: NumericLiteral<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn BigIntLiteral(node: BigIntLiteral<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn BooleanLiteral(node: BooleanLiteral<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn NullLiteral(node: NullLiteral<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn RegExpLiteral(node: RegExpLiteral<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TemplateLiteral(node: TemplateLiteral<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn BinaryExpression(node: BinaryExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn LogicalExpression(node: LogicalExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn UnaryExpression(node: UnaryExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn UpdateExpression(node: UpdateExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn AssignmentExpression(node: AssignmentExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ConditionalExpression(node: ConditionalExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn SequenceExpression(node: SequenceExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn MemberExpression(node: MemberExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn CallExpression(node: CallExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ChainExpression(node: ChainExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn NewExpression(node: NewExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TaggedTemplateExpression(node: TaggedTemplateExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ArrowFunctionExpression(node: ArrowFunctionExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ArrayExpression(node: ArrayExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ObjectExpression(node: ObjectExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ParenthesizedExpression(node: ParenthesizedExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn Function(node: Function<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn Class(node: Class<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ImportExpression(node: ImportExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn AwaitExpression(node: AwaitExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn YieldExpression(node: YieldExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn PrivateIdentifier(node: PrivateIdentifier<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsAsExpression(node: TsAsExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsSatisfiesExpression(node: TsSatisfiesExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsTypeAssertion(node: TsTypeAssertion<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsNonNullExpression(node: TsNonNullExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsInstantiationExpression(node: TsInstantiationExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn JsxElement(node: JsxElement<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn JsxFragment(node: JsxFragment<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> BindingPattern<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<BindingPattern<B>> for NodeId<B> {
    #[inline]
    fn from(node: BindingPattern<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for BindingPattern<B> {}
impl<B> AstNode<B> for BindingPattern<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for BindingPattern<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for BindingPattern<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> BindingPattern<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn BindingIdentifier(node: BindingIdentifier<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn SimpleAssignmentTarget(node: SimpleAssignmentTarget<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn AssignmentPattern(node: AssignmentPattern<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn BindingRestElement(node: BindingRestElement<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ArrayPattern(node: ArrayPattern<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ObjectPattern(node: ObjectPattern<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> AssignmentTarget<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<AssignmentTarget<B>> for NodeId<B> {
    #[inline]
    fn from(node: AssignmentTarget<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for AssignmentTarget<B> {}
impl<B> AstNode<B> for AssignmentTarget<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for AssignmentTarget<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for AssignmentTarget<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> AssignmentTarget<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn SimpleAssignmentTarget(node: SimpleAssignmentTarget<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ArrayAssignmentTarget(node: ArrayPattern<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ObjectAssignmentTarget(node: ObjectPattern<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> SimpleAssignmentTarget<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<SimpleAssignmentTarget<B>> for NodeId<B> {
    #[inline]
    fn from(node: SimpleAssignmentTarget<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for SimpleAssignmentTarget<B> {}
impl<B> AstNode<B> for SimpleAssignmentTarget<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for SimpleAssignmentTarget<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for SimpleAssignmentTarget<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> SimpleAssignmentTarget<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn IdentifierReference(node: IdentifierReference<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn MemberExpression(node: MemberExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsAsExpression(node: TsAsExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsSatisfiesExpression(node: TsSatisfiesExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsTypeAssertion(node: TsTypeAssertion<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsNonNullExpression(node: TsNonNullExpression<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> PropertyKey<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<PropertyKey<B>> for NodeId<B> {
    #[inline]
    fn from(node: PropertyKey<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for PropertyKey<B> {}
impl<B> AstNode<B> for PropertyKey<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for PropertyKey<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for PropertyKey<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> PropertyKey<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn IdentifierName(node: IdentifierName<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn Expr(node: Expr<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> ModuleExportName<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ModuleExportName<B>> for NodeId<B> {
    #[inline]
    fn from(node: ModuleExportName<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ModuleExportName<B> {}
impl<B> AstNode<B> for ModuleExportName<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ModuleExportName<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ModuleExportName<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ModuleExportName<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn IdentifierName(node: IdentifierName<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn StringLiteral(node: StringLiteral<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> Argument<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<Argument<B>> for NodeId<B> {
    #[inline]
    fn from(node: Argument<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for Argument<B> {}
impl<B> AstNode<B> for Argument<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for Argument<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for Argument<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> Argument<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn Expr(node: Expr<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn SpreadElement(node: SpreadElement<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> ObjectPropertyKind<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ObjectPropertyKind<B>> for NodeId<B> {
    #[inline]
    fn from(node: ObjectPropertyKind<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ObjectPropertyKind<B> {}
impl<B> AstNode<B> for ObjectPropertyKind<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ObjectPropertyKind<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ObjectPropertyKind<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ObjectPropertyKind<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn ObjectProperty(node: ObjectProperty<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn SpreadElement(node: SpreadElement<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> ForStatementInit<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ForStatementInit<B>> for NodeId<B> {
    #[inline]
    fn from(node: ForStatementInit<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ForStatementInit<B> {}
impl<B> AstNode<B> for ForStatementInit<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ForStatementInit<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ForStatementInit<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ForStatementInit<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn VariableDeclaration(node: VariableDeclaration<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn Expr(node: Expr<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> ForStatementLeft<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ForStatementLeft<B>> for NodeId<B> {
    #[inline]
    fn from(node: ForStatementLeft<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ForStatementLeft<B> {}
impl<B> AstNode<B> for ForStatementLeft<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ForStatementLeft<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ForStatementLeft<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ForStatementLeft<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn VariableDeclaration(node: VariableDeclaration<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn AssignmentTarget(node: AssignmentTarget<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> ArrowFunctionBody<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ArrowFunctionBody<B>> for NodeId<B> {
    #[inline]
    fn from(node: ArrowFunctionBody<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ArrowFunctionBody<B> {}
impl<B> AstNode<B> for ArrowFunctionBody<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ArrowFunctionBody<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ArrowFunctionBody<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ArrowFunctionBody<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn FunctionBody(node: FunctionBody<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn Expr(node: Expr<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> FormalParameterItem<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<FormalParameterItem<B>> for NodeId<B> {
    #[inline]
    fn from(node: FormalParameterItem<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for FormalParameterItem<B> {}
impl<B> AstNode<B> for FormalParameterItem<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for FormalParameterItem<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for FormalParameterItem<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> FormalParameterItem<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn FormalParameter(node: FormalParameter<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsParameterProperty(node: TsParameterProperty<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> FormalParameterPattern<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<FormalParameterPattern<B>> for NodeId<B> {
    #[inline]
    fn from(node: FormalParameterPattern<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for FormalParameterPattern<B> {}
impl<B> AstNode<B> for FormalParameterPattern<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for FormalParameterPattern<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for FormalParameterPattern<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> FormalParameterPattern<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn BindingIdentifier(node: BindingIdentifier<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ArrayPattern(node: ArrayPattern<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ObjectPattern(node: ObjectPattern<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> ClassElement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ClassElement<B>> for NodeId<B> {
    #[inline]
    fn from(node: ClassElement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ClassElement<B> {}
impl<B> AstNode<B> for ClassElement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ClassElement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ClassElement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ClassElement<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn MethodDefinition(node: MethodDefinition<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn PropertyDefinition(node: PropertyDefinition<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn StaticBlock(node: StaticBlock<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsMethodDefinition(node: TsMethodDefinition<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsIndexSignature(node: TsIndexSignature<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> ImportDeclarationSpecifier<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ImportDeclarationSpecifier<B>> for NodeId<B> {
    #[inline]
    fn from(node: ImportDeclarationSpecifier<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ImportDeclarationSpecifier<B> {}
impl<B> AstNode<B> for ImportDeclarationSpecifier<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ImportDeclarationSpecifier<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ImportDeclarationSpecifier<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ImportDeclarationSpecifier<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn ImportSpecifier(node: ImportSpecifier<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ImportDefaultSpecifier(node: ImportDefaultSpecifier<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ImportNamespaceSpecifier(node: ImportNamespaceSpecifier<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> ExportDefaultDeclarationKind<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ExportDefaultDeclarationKind<B>> for NodeId<B> {
    #[inline]
    fn from(node: ExportDefaultDeclarationKind<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ExportDefaultDeclarationKind<B> {}
impl<B> AstNode<B> for ExportDefaultDeclarationKind<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ExportDefaultDeclarationKind<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ExportDefaultDeclarationKind<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ExportDefaultDeclarationKind<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn Expr(node: Expr<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn Function(node: Function<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn Class(node: Class<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsFunction(node: TsFunction<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsInterfaceDeclaration(node: TsInterfaceDeclaration<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> Super<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<Super<B>> for NodeId<B> {
    #[inline]
    fn from(node: Super<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for Super<B> {}
impl<B> AstNode<B> for Super<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for Super<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for Super<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ThisExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ThisExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: ThisExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ThisExpression<B> {}
impl<B> AstNode<B> for ThisExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ThisExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ThisExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> StringLiteral<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<StringLiteral<B>> for NodeId<B> {
    #[inline]
    fn from(node: StringLiteral<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for StringLiteral<B> {}
impl<B> AstNode<B> for StringLiteral<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for StringLiteral<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for StringLiteral<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> NumericLiteral<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<NumericLiteral<B>> for NodeId<B> {
    #[inline]
    fn from(node: NumericLiteral<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for NumericLiteral<B> {}
impl<B> AstNode<B> for NumericLiteral<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for NumericLiteral<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for NumericLiteral<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> BigIntLiteral<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<BigIntLiteral<B>> for NodeId<B> {
    #[inline]
    fn from(node: BigIntLiteral<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for BigIntLiteral<B> {}
impl<B> AstNode<B> for BigIntLiteral<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for BigIntLiteral<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for BigIntLiteral<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> BooleanLiteral<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<BooleanLiteral<B>> for NodeId<B> {
    #[inline]
    fn from(node: BooleanLiteral<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for BooleanLiteral<B> {}
impl<B> AstNode<B> for BooleanLiteral<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for BooleanLiteral<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for BooleanLiteral<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> NullLiteral<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<NullLiteral<B>> for NodeId<B> {
    #[inline]
    fn from(node: NullLiteral<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for NullLiteral<B> {}
impl<B> AstNode<B> for NullLiteral<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for NullLiteral<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for NullLiteral<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> RegExpLiteral<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<RegExpLiteral<B>> for NodeId<B> {
    #[inline]
    fn from(node: RegExpLiteral<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for RegExpLiteral<B> {}
impl<B> AstNode<B> for RegExpLiteral<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for RegExpLiteral<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for RegExpLiteral<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TemplateLiteral<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TemplateLiteral<B>> for NodeId<B> {
    #[inline]
    fn from(node: TemplateLiteral<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TemplateLiteral<B> {}
impl<B> AstNode<B> for TemplateLiteral<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TemplateLiteral<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TemplateLiteral<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TemplateElement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TemplateElement<B>> for NodeId<B> {
    #[inline]
    fn from(node: TemplateElement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TemplateElement<B> {}
impl<B> AstNode<B> for TemplateElement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TemplateElement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TemplateElement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> IdentifierReference<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<IdentifierReference<B>> for NodeId<B> {
    #[inline]
    fn from(node: IdentifierReference<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for IdentifierReference<B> {}
impl<B> AstNode<B> for IdentifierReference<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for IdentifierReference<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for IdentifierReference<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> PrivateIdentifier<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<PrivateIdentifier<B>> for NodeId<B> {
    #[inline]
    fn from(node: PrivateIdentifier<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for PrivateIdentifier<B> {}
impl<B> AstNode<B> for PrivateIdentifier<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for PrivateIdentifier<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for PrivateIdentifier<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> BindingIdentifier<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<BindingIdentifier<B>> for NodeId<B> {
    #[inline]
    fn from(node: BindingIdentifier<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for BindingIdentifier<B> {}
impl<B> AstNode<B> for BindingIdentifier<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for BindingIdentifier<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for BindingIdentifier<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> IdentifierName<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<IdentifierName<B>> for NodeId<B> {
    #[inline]
    fn from(node: IdentifierName<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for IdentifierName<B> {}
impl<B> AstNode<B> for IdentifierName<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for IdentifierName<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for IdentifierName<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> LabelIdentifier<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<LabelIdentifier<B>> for NodeId<B> {
    #[inline]
    fn from(node: LabelIdentifier<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for LabelIdentifier<B> {}
impl<B> AstNode<B> for LabelIdentifier<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for LabelIdentifier<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for LabelIdentifier<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> AssignmentPattern<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<AssignmentPattern<B>> for NodeId<B> {
    #[inline]
    fn from(node: AssignmentPattern<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for AssignmentPattern<B> {}
impl<B> AstNode<B> for AssignmentPattern<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for AssignmentPattern<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for AssignmentPattern<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> BindingRestElement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<BindingRestElement<B>> for NodeId<B> {
    #[inline]
    fn from(node: BindingRestElement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for BindingRestElement<B> {}
impl<B> AstNode<B> for BindingRestElement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for BindingRestElement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for BindingRestElement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ArrayPattern<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ArrayPattern<B>> for NodeId<B> {
    #[inline]
    fn from(node: ArrayPattern<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ArrayPattern<B> {}
impl<B> AstNode<B> for ArrayPattern<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ArrayPattern<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ArrayPattern<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ObjectPattern<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ObjectPattern<B>> for NodeId<B> {
    #[inline]
    fn from(node: ObjectPattern<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ObjectPattern<B> {}
impl<B> AstNode<B> for ObjectPattern<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ObjectPattern<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ObjectPattern<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> BindingProperty<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<BindingProperty<B>> for NodeId<B> {
    #[inline]
    fn from(node: BindingProperty<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for BindingProperty<B> {}
impl<B> AstNode<B> for BindingProperty<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for BindingProperty<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for BindingProperty<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> BinaryExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<BinaryExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: BinaryExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for BinaryExpression<B> {}
impl<B> AstNode<B> for BinaryExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for BinaryExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for BinaryExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> LogicalExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<LogicalExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: LogicalExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for LogicalExpression<B> {}
impl<B> AstNode<B> for LogicalExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for LogicalExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for LogicalExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ConditionalExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ConditionalExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: ConditionalExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ConditionalExpression<B> {}
impl<B> AstNode<B> for ConditionalExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ConditionalExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ConditionalExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> UnaryExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<UnaryExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: UnaryExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for UnaryExpression<B> {}
impl<B> AstNode<B> for UnaryExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for UnaryExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for UnaryExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> UpdateExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<UpdateExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: UpdateExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for UpdateExpression<B> {}
impl<B> AstNode<B> for UpdateExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for UpdateExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for UpdateExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> AssignmentExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<AssignmentExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: AssignmentExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for AssignmentExpression<B> {}
impl<B> AstNode<B> for AssignmentExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for AssignmentExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for AssignmentExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> VariableDeclaration<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<VariableDeclaration<B>> for NodeId<B> {
    #[inline]
    fn from(node: VariableDeclaration<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for VariableDeclaration<B> {}
impl<B> AstNode<B> for VariableDeclaration<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for VariableDeclaration<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for VariableDeclaration<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> VariableDeclarator<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<VariableDeclarator<B>> for NodeId<B> {
    #[inline]
    fn from(node: VariableDeclarator<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for VariableDeclarator<B> {}
impl<B> AstNode<B> for VariableDeclarator<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for VariableDeclarator<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for VariableDeclarator<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> IfStatement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<IfStatement<B>> for NodeId<B> {
    #[inline]
    fn from(node: IfStatement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for IfStatement<B> {}
impl<B> AstNode<B> for IfStatement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for IfStatement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for IfStatement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> SwitchStatement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<SwitchStatement<B>> for NodeId<B> {
    #[inline]
    fn from(node: SwitchStatement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for SwitchStatement<B> {}
impl<B> AstNode<B> for SwitchStatement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for SwitchStatement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for SwitchStatement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> SwitchCase<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<SwitchCase<B>> for NodeId<B> {
    #[inline]
    fn from(node: SwitchCase<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for SwitchCase<B> {}
impl<B> AstNode<B> for SwitchCase<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for SwitchCase<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for SwitchCase<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ForStatement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ForStatement<B>> for NodeId<B> {
    #[inline]
    fn from(node: ForStatement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ForStatement<B> {}
impl<B> AstNode<B> for ForStatement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ForStatement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ForStatement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ForInStatement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ForInStatement<B>> for NodeId<B> {
    #[inline]
    fn from(node: ForInStatement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ForInStatement<B> {}
impl<B> AstNode<B> for ForInStatement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ForInStatement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ForInStatement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ForOfStatement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ForOfStatement<B>> for NodeId<B> {
    #[inline]
    fn from(node: ForOfStatement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ForOfStatement<B> {}
impl<B> AstNode<B> for ForOfStatement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ForOfStatement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ForOfStatement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TryStatement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TryStatement<B>> for NodeId<B> {
    #[inline]
    fn from(node: TryStatement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TryStatement<B> {}
impl<B> AstNode<B> for TryStatement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TryStatement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TryStatement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> CatchClause<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<CatchClause<B>> for NodeId<B> {
    #[inline]
    fn from(node: CatchClause<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for CatchClause<B> {}
impl<B> AstNode<B> for CatchClause<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for CatchClause<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for CatchClause<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> BreakStatement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<BreakStatement<B>> for NodeId<B> {
    #[inline]
    fn from(node: BreakStatement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for BreakStatement<B> {}
impl<B> AstNode<B> for BreakStatement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for BreakStatement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for BreakStatement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ContinueStatement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ContinueStatement<B>> for NodeId<B> {
    #[inline]
    fn from(node: ContinueStatement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ContinueStatement<B> {}
impl<B> AstNode<B> for ContinueStatement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ContinueStatement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ContinueStatement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> LabeledStatement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<LabeledStatement<B>> for NodeId<B> {
    #[inline]
    fn from(node: LabeledStatement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for LabeledStatement<B> {}
impl<B> AstNode<B> for LabeledStatement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for LabeledStatement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for LabeledStatement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ExpressionStatement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ExpressionStatement<B>> for NodeId<B> {
    #[inline]
    fn from(node: ExpressionStatement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ExpressionStatement<B> {}
impl<B> AstNode<B> for ExpressionStatement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ExpressionStatement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ExpressionStatement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ReturnStatement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ReturnStatement<B>> for NodeId<B> {
    #[inline]
    fn from(node: ReturnStatement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ReturnStatement<B> {}
impl<B> AstNode<B> for ReturnStatement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ReturnStatement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ReturnStatement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ThrowStatement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ThrowStatement<B>> for NodeId<B> {
    #[inline]
    fn from(node: ThrowStatement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ThrowStatement<B> {}
impl<B> AstNode<B> for ThrowStatement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ThrowStatement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ThrowStatement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> DebuggerStatement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<DebuggerStatement<B>> for NodeId<B> {
    #[inline]
    fn from(node: DebuggerStatement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for DebuggerStatement<B> {}
impl<B> AstNode<B> for DebuggerStatement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for DebuggerStatement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for DebuggerStatement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> EmptyStatement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<EmptyStatement<B>> for NodeId<B> {
    #[inline]
    fn from(node: EmptyStatement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for EmptyStatement<B> {}
impl<B> AstNode<B> for EmptyStatement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for EmptyStatement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for EmptyStatement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> Directive<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<Directive<B>> for NodeId<B> {
    #[inline]
    fn from(node: Directive<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for Directive<B> {}
impl<B> AstNode<B> for Directive<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for Directive<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for Directive<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> Decorator<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<Decorator<B>> for NodeId<B> {
    #[inline]
    fn from(node: Decorator<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for Decorator<B> {}
impl<B> AstNode<B> for Decorator<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for Decorator<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for Decorator<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> Class<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<Class<B>> for NodeId<B> {
    #[inline]
    fn from(node: Class<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for Class<B> {}
impl<B> AstNode<B> for Class<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for Class<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for Class<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ClassBody<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ClassBody<B>> for NodeId<B> {
    #[inline]
    fn from(node: ClassBody<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ClassBody<B> {}
impl<B> AstNode<B> for ClassBody<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ClassBody<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ClassBody<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> MethodDefinition<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<MethodDefinition<B>> for NodeId<B> {
    #[inline]
    fn from(node: MethodDefinition<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for MethodDefinition<B> {}
impl<B> AstNode<B> for MethodDefinition<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for MethodDefinition<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for MethodDefinition<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> PropertyDefinition<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<PropertyDefinition<B>> for NodeId<B> {
    #[inline]
    fn from(node: PropertyDefinition<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for PropertyDefinition<B> {}
impl<B> AstNode<B> for PropertyDefinition<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for PropertyDefinition<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for PropertyDefinition<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> StaticBlock<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<StaticBlock<B>> for NodeId<B> {
    #[inline]
    fn from(node: StaticBlock<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for StaticBlock<B> {}
impl<B> AstNode<B> for StaticBlock<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for StaticBlock<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for StaticBlock<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> Function<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<Function<B>> for NodeId<B> {
    #[inline]
    fn from(node: Function<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for Function<B> {}
impl<B> AstNode<B> for Function<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for Function<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for Function<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> FunctionBody<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<FunctionBody<B>> for NodeId<B> {
    #[inline]
    fn from(node: FunctionBody<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for FunctionBody<B> {}
impl<B> AstNode<B> for FunctionBody<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for FunctionBody<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for FunctionBody<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> BlockStatement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<BlockStatement<B>> for NodeId<B> {
    #[inline]
    fn from(node: BlockStatement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for BlockStatement<B> {}
impl<B> AstNode<B> for BlockStatement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for BlockStatement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for BlockStatement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> WhileStatement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<WhileStatement<B>> for NodeId<B> {
    #[inline]
    fn from(node: WhileStatement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for WhileStatement<B> {}
impl<B> AstNode<B> for WhileStatement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for WhileStatement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for WhileStatement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> DoWhileStatement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<DoWhileStatement<B>> for NodeId<B> {
    #[inline]
    fn from(node: DoWhileStatement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for DoWhileStatement<B> {}
impl<B> AstNode<B> for DoWhileStatement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for DoWhileStatement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for DoWhileStatement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> WithStatement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<WithStatement<B>> for NodeId<B> {
    #[inline]
    fn from(node: WithStatement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for WithStatement<B> {}
impl<B> AstNode<B> for WithStatement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for WithStatement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for WithStatement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> FormalParameters<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<FormalParameters<B>> for NodeId<B> {
    #[inline]
    fn from(node: FormalParameters<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for FormalParameters<B> {}
impl<B> AstNode<B> for FormalParameters<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for FormalParameters<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for FormalParameters<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> FormalParameter<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<FormalParameter<B>> for NodeId<B> {
    #[inline]
    fn from(node: FormalParameter<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for FormalParameter<B> {}
impl<B> AstNode<B> for FormalParameter<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for FormalParameter<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for FormalParameter<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> FormalParameterRest<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<FormalParameterRest<B>> for NodeId<B> {
    #[inline]
    fn from(node: FormalParameterRest<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for FormalParameterRest<B> {}
impl<B> AstNode<B> for FormalParameterRest<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for FormalParameterRest<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for FormalParameterRest<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ArrayExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ArrayExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: ArrayExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ArrayExpression<B> {}
impl<B> AstNode<B> for ArrayExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ArrayExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ArrayExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ObjectExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ObjectExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: ObjectExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ObjectExpression<B> {}
impl<B> AstNode<B> for ObjectExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ObjectExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ObjectExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> SpreadElement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<SpreadElement<B>> for NodeId<B> {
    #[inline]
    fn from(node: SpreadElement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for SpreadElement<B> {}
impl<B> AstNode<B> for SpreadElement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for SpreadElement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for SpreadElement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ObjectProperty<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ObjectProperty<B>> for NodeId<B> {
    #[inline]
    fn from(node: ObjectProperty<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ObjectProperty<B> {}
impl<B> AstNode<B> for ObjectProperty<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ObjectProperty<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ObjectProperty<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ParenthesizedExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ParenthesizedExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: ParenthesizedExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ParenthesizedExpression<B> {}
impl<B> AstNode<B> for ParenthesizedExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ParenthesizedExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ParenthesizedExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ArrowFunctionExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ArrowFunctionExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: ArrowFunctionExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ArrowFunctionExpression<B> {}
impl<B> AstNode<B> for ArrowFunctionExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ArrowFunctionExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ArrowFunctionExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> SequenceExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<SequenceExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: SequenceExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for SequenceExpression<B> {}
impl<B> AstNode<B> for SequenceExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for SequenceExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for SequenceExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> MemberExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<MemberExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: MemberExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for MemberExpression<B> {}
impl<B> AstNode<B> for MemberExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for MemberExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for MemberExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> CallExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<CallExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: CallExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for CallExpression<B> {}
impl<B> AstNode<B> for CallExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for CallExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for CallExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ChainExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ChainExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: ChainExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ChainExpression<B> {}
impl<B> AstNode<B> for ChainExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ChainExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ChainExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TaggedTemplateExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TaggedTemplateExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: TaggedTemplateExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TaggedTemplateExpression<B> {}
impl<B> AstNode<B> for TaggedTemplateExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TaggedTemplateExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TaggedTemplateExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> NewExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<NewExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: NewExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for NewExpression<B> {}
impl<B> AstNode<B> for NewExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for NewExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for NewExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> AwaitExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<AwaitExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: AwaitExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for AwaitExpression<B> {}
impl<B> AstNode<B> for AwaitExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for AwaitExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for AwaitExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> YieldExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<YieldExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: YieldExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for YieldExpression<B> {}
impl<B> AstNode<B> for YieldExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for YieldExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for YieldExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> MetaProperty<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<MetaProperty<B>> for NodeId<B> {
    #[inline]
    fn from(node: MetaProperty<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for MetaProperty<B> {}
impl<B> AstNode<B> for MetaProperty<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for MetaProperty<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for MetaProperty<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ImportExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ImportExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: ImportExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ImportExpression<B> {}
impl<B> AstNode<B> for ImportExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ImportExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ImportExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ImportDeclaration<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ImportDeclaration<B>> for NodeId<B> {
    #[inline]
    fn from(node: ImportDeclaration<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ImportDeclaration<B> {}
impl<B> AstNode<B> for ImportDeclaration<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ImportDeclaration<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ImportDeclaration<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ImportSpecifier<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ImportSpecifier<B>> for NodeId<B> {
    #[inline]
    fn from(node: ImportSpecifier<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ImportSpecifier<B> {}
impl<B> AstNode<B> for ImportSpecifier<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ImportSpecifier<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ImportSpecifier<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ImportDefaultSpecifier<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ImportDefaultSpecifier<B>> for NodeId<B> {
    #[inline]
    fn from(node: ImportDefaultSpecifier<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ImportDefaultSpecifier<B> {}
impl<B> AstNode<B> for ImportDefaultSpecifier<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ImportDefaultSpecifier<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ImportDefaultSpecifier<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ImportNamespaceSpecifier<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ImportNamespaceSpecifier<B>> for NodeId<B> {
    #[inline]
    fn from(node: ImportNamespaceSpecifier<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ImportNamespaceSpecifier<B> {}
impl<B> AstNode<B> for ImportNamespaceSpecifier<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ImportNamespaceSpecifier<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ImportNamespaceSpecifier<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ImportAttribute<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ImportAttribute<B>> for NodeId<B> {
    #[inline]
    fn from(node: ImportAttribute<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ImportAttribute<B> {}
impl<B> AstNode<B> for ImportAttribute<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ImportAttribute<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ImportAttribute<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ExportNamedDeclaration<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ExportNamedDeclaration<B>> for NodeId<B> {
    #[inline]
    fn from(node: ExportNamedDeclaration<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ExportNamedDeclaration<B> {}
impl<B> AstNode<B> for ExportNamedDeclaration<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ExportNamedDeclaration<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ExportNamedDeclaration<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ExportDefaultDeclaration<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ExportDefaultDeclaration<B>> for NodeId<B> {
    #[inline]
    fn from(node: ExportDefaultDeclaration<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ExportDefaultDeclaration<B> {}
impl<B> AstNode<B> for ExportDefaultDeclaration<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ExportDefaultDeclaration<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ExportDefaultDeclaration<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ExportAllDeclaration<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ExportAllDeclaration<B>> for NodeId<B> {
    #[inline]
    fn from(node: ExportAllDeclaration<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ExportAllDeclaration<B> {}
impl<B> AstNode<B> for ExportAllDeclaration<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ExportAllDeclaration<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ExportAllDeclaration<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> ExportSpecifier<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<ExportSpecifier<B>> for NodeId<B> {
    #[inline]
    fn from(node: ExportSpecifier<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for ExportSpecifier<B> {}
impl<B> AstNode<B> for ExportSpecifier<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for ExportSpecifier<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for ExportSpecifier<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> Hashbang<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<Hashbang<B>> for NodeId<B> {
    #[inline]
    fn from(node: Hashbang<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for Hashbang<B> {}
impl<B> AstNode<B> for Hashbang<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for Hashbang<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for Hashbang<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsType<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsType<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsType<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsType<B> {}
impl<B> AstNode<B> for TsType<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsType<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsType<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsType<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsAnyKeyword(node: TsAnyKeyword<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsUnknownKeyword(node: TsUnknownKeyword<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsNeverKeyword(node: TsNeverKeyword<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsVoidKeyword(node: TsVoidKeyword<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsNullKeyword(node: TsNullKeyword<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsUndefinedKeyword(node: TsUndefinedKeyword<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsStringKeyword(node: TsStringKeyword<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsNumberKeyword(node: TsNumberKeyword<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsBigIntKeyword(node: TsBigIntKeyword<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsBooleanKeyword(node: TsBooleanKeyword<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsSymbolKeyword(node: TsSymbolKeyword<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsObjectKeyword(node: TsObjectKeyword<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsIntrinsicKeyword(node: TsIntrinsicKeyword<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsThisType(node: TsThisType<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsTypeReference(node: TsTypeReference<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsTypeQuery(node: TsTypeQuery<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsImportType(node: TsImportType<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsLiteralType(node: TsLiteralType<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsTemplateLiteralType(node: TsTemplateLiteralType<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsArrayType(node: TsArrayType<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsIndexedAccessType(node: TsIndexedAccessType<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsTupleType(node: TsTupleType<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsOptionalType(node: TsOptionalType<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsRestType(node: TsRestType<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsJsDocNullableType(node: TsJsDocNullableType<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsJsDocNonNullableType(node: TsJsDocNonNullableType<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsJsDocUnknownType(node: TsJsDocUnknownType<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsUnionType(node: TsUnionType<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsIntersectionType(node: TsIntersectionType<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsConditionalType(node: TsConditionalType<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsInferType(node: TsInferType<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsTypeOperator(node: TsTypeOperator<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsParenthesizedType(node: TsParenthesizedType<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsFunctionType(node: TsFunctionType<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsConstructorType(node: TsConstructorType<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsTypePredicate(node: TsTypePredicate<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsTypeLiteral(node: TsTypeLiteral<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsMappedType(node: TsMappedType<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> TsTypeName<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsTypeName<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsTypeName<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsTypeName<B> {}
impl<B> AstNode<B> for TsTypeName<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsTypeName<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsTypeName<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsTypeName<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn IdentifierReference(node: IdentifierReference<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsQualifiedName(node: TsQualifiedName<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> TsQualifiedNameLeft<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsQualifiedNameLeft<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsQualifiedNameLeft<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsQualifiedNameLeft<B> {}
impl<B> AstNode<B> for TsQualifiedNameLeft<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsQualifiedNameLeft<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsQualifiedNameLeft<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsQualifiedNameLeft<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn IdentifierReference(node: IdentifierReference<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn IdentifierName(node: IdentifierName<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn BindingIdentifier(node: BindingIdentifier<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ThisExpression(node: ThisExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsQualifiedName(node: TsQualifiedName<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> TsImportTypeQualifier<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsImportTypeQualifier<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsImportTypeQualifier<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsImportTypeQualifier<B> {}
impl<B> AstNode<B> for TsImportTypeQualifier<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsImportTypeQualifier<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsImportTypeQualifier<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsImportTypeQualifier<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn IdentifierName(node: IdentifierName<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsQualifiedName(node: TsQualifiedName<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> TsTypeQueryExprName<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsTypeQueryExprName<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsTypeQueryExprName<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsTypeQueryExprName<B> {}
impl<B> AstNode<B> for TsTypeQueryExprName<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsTypeQueryExprName<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsTypeQueryExprName<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsTypeQueryExprName<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsTypeName(node: TsTypeName<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn ThisExpression(node: ThisExpression<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsImportType(node: TsImportType<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> TsLiteral<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsLiteral<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsLiteral<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsLiteral<B> {}
impl<B> AstNode<B> for TsLiteral<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsLiteral<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsLiteral<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsLiteral<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn StringLiteral(node: StringLiteral<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn NumericLiteral(node: NumericLiteral<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn BigIntLiteral(node: BigIntLiteral<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn BooleanLiteral(node: BooleanLiteral<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TemplateLiteral(node: TemplateLiteral<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn UnaryExpression(node: UnaryExpression<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> TsTupleElement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsTupleElement<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsTupleElement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsTupleElement<B> {}
impl<B> AstNode<B> for TsTupleElement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsTupleElement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsTupleElement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsTupleElement<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsType(node: TsType<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsNamedTupleMember(node: TsNamedTupleMember<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> TsTypeElement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsTypeElement<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsTypeElement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsTypeElement<B> {}
impl<B> AstNode<B> for TsTypeElement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsTypeElement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsTypeElement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsTypeElement<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsPropertySignature(node: TsPropertySignature<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsMethodSignature(node: TsMethodSignature<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsCallSignatureDeclaration(node: TsCallSignatureDeclaration<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsConstructSignatureDeclaration(node: TsConstructSignatureDeclaration<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsIndexSignature(node: TsIndexSignature<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> TsTypePredicateName<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsTypePredicateName<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsTypePredicateName<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsTypePredicateName<B> {}
impl<B> AstNode<B> for TsTypePredicateName<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsTypePredicateName<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsTypePredicateName<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsTypePredicateName<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn IdentifierName(node: IdentifierName<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsThisType(node: TsThisType<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> TsEnumMemberName<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsEnumMemberName<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsEnumMemberName<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsEnumMemberName<B> {}
impl<B> AstNode<B> for TsEnumMemberName<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsEnumMemberName<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsEnumMemberName<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsEnumMemberName<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn IdentifierName(node: IdentifierName<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn StringLiteral(node: StringLiteral<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TemplateLiteral(node: TemplateLiteral<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> TsModuleName<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsModuleName<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsModuleName<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsModuleName<B> {}
impl<B> AstNode<B> for TsModuleName<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsModuleName<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsModuleName<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsModuleName<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn BindingIdentifier(node: BindingIdentifier<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn StringLiteral(node: StringLiteral<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsQualifiedName(node: TsQualifiedName<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> TsModuleBody<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsModuleBody<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsModuleBody<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsModuleBody<B> {}
impl<B> AstNode<B> for TsModuleBody<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsModuleBody<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsModuleBody<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsModuleBody<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsModuleBlock(node: TsModuleBlock<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsModuleDeclaration(node: TsModuleDeclaration<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> TsModuleReference<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsModuleReference<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsModuleReference<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsModuleReference<B> {}
impl<B> AstNode<B> for TsModuleReference<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsModuleReference<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsModuleReference<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsModuleReference<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsTypeName(node: TsTypeName<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn TsExternalModuleReference(node: TsExternalModuleReference<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> TsFunction<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsFunction<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsFunction<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsFunction<B> {}
impl<B> AstNode<B> for TsFunction<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsFunction<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsFunction<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsMethodDefinition<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsMethodDefinition<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsMethodDefinition<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsMethodDefinition<B> {}
impl<B> AstNode<B> for TsMethodDefinition<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsMethodDefinition<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsMethodDefinition<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsTypeAnnotation<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsTypeAnnotation<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsTypeAnnotation<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsTypeAnnotation<B> {}
impl<B> AstNode<B> for TsTypeAnnotation<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsTypeAnnotation<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsTypeAnnotation<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsAnyKeyword<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsAnyKeyword<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsAnyKeyword<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsAnyKeyword<B> {}
impl<B> AstNode<B> for TsAnyKeyword<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsAnyKeyword<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsAnyKeyword<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsUnknownKeyword<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsUnknownKeyword<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsUnknownKeyword<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsUnknownKeyword<B> {}
impl<B> AstNode<B> for TsUnknownKeyword<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsUnknownKeyword<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsUnknownKeyword<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsNeverKeyword<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsNeverKeyword<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsNeverKeyword<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsNeverKeyword<B> {}
impl<B> AstNode<B> for TsNeverKeyword<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsNeverKeyword<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsNeverKeyword<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsVoidKeyword<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsVoidKeyword<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsVoidKeyword<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsVoidKeyword<B> {}
impl<B> AstNode<B> for TsVoidKeyword<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsVoidKeyword<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsVoidKeyword<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsNullKeyword<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsNullKeyword<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsNullKeyword<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsNullKeyword<B> {}
impl<B> AstNode<B> for TsNullKeyword<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsNullKeyword<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsNullKeyword<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsUndefinedKeyword<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsUndefinedKeyword<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsUndefinedKeyword<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsUndefinedKeyword<B> {}
impl<B> AstNode<B> for TsUndefinedKeyword<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsUndefinedKeyword<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsUndefinedKeyword<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsStringKeyword<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsStringKeyword<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsStringKeyword<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsStringKeyword<B> {}
impl<B> AstNode<B> for TsStringKeyword<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsStringKeyword<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsStringKeyword<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsNumberKeyword<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsNumberKeyword<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsNumberKeyword<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsNumberKeyword<B> {}
impl<B> AstNode<B> for TsNumberKeyword<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsNumberKeyword<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsNumberKeyword<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsBigIntKeyword<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsBigIntKeyword<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsBigIntKeyword<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsBigIntKeyword<B> {}
impl<B> AstNode<B> for TsBigIntKeyword<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsBigIntKeyword<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsBigIntKeyword<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsBooleanKeyword<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsBooleanKeyword<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsBooleanKeyword<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsBooleanKeyword<B> {}
impl<B> AstNode<B> for TsBooleanKeyword<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsBooleanKeyword<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsBooleanKeyword<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsSymbolKeyword<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsSymbolKeyword<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsSymbolKeyword<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsSymbolKeyword<B> {}
impl<B> AstNode<B> for TsSymbolKeyword<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsSymbolKeyword<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsSymbolKeyword<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsObjectKeyword<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsObjectKeyword<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsObjectKeyword<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsObjectKeyword<B> {}
impl<B> AstNode<B> for TsObjectKeyword<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsObjectKeyword<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsObjectKeyword<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsIntrinsicKeyword<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsIntrinsicKeyword<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsIntrinsicKeyword<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsIntrinsicKeyword<B> {}
impl<B> AstNode<B> for TsIntrinsicKeyword<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsIntrinsicKeyword<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsIntrinsicKeyword<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsThisType<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsThisType<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsThisType<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsThisType<B> {}
impl<B> AstNode<B> for TsThisType<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsThisType<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsThisType<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsTypeReference<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsTypeReference<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsTypeReference<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsTypeReference<B> {}
impl<B> AstNode<B> for TsTypeReference<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsTypeReference<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsTypeReference<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsQualifiedName<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsQualifiedName<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsQualifiedName<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsQualifiedName<B> {}
impl<B> AstNode<B> for TsQualifiedName<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsQualifiedName<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsQualifiedName<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsTypeQuery<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsTypeQuery<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsTypeQuery<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsTypeQuery<B> {}
impl<B> AstNode<B> for TsTypeQuery<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsTypeQuery<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsTypeQuery<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsImportType<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsImportType<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsImportType<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsImportType<B> {}
impl<B> AstNode<B> for TsImportType<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsImportType<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsImportType<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsTypeParameter<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsTypeParameter<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsTypeParameter<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsTypeParameter<B> {}
impl<B> AstNode<B> for TsTypeParameter<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsTypeParameter<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsTypeParameter<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsTypeParameterDeclaration<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsTypeParameterDeclaration<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsTypeParameterDeclaration<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsTypeParameterDeclaration<B> {}
impl<B> AstNode<B> for TsTypeParameterDeclaration<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsTypeParameterDeclaration<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsTypeParameterDeclaration<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsTypeParameterInstantiation<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsTypeParameterInstantiation<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsTypeParameterInstantiation<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsTypeParameterInstantiation<B> {}
impl<B> AstNode<B> for TsTypeParameterInstantiation<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsTypeParameterInstantiation<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsTypeParameterInstantiation<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsLiteralType<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsLiteralType<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsLiteralType<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsLiteralType<B> {}
impl<B> AstNode<B> for TsLiteralType<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsLiteralType<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsLiteralType<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsTemplateLiteralType<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsTemplateLiteralType<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsTemplateLiteralType<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsTemplateLiteralType<B> {}
impl<B> AstNode<B> for TsTemplateLiteralType<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsTemplateLiteralType<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsTemplateLiteralType<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsArrayType<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsArrayType<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsArrayType<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsArrayType<B> {}
impl<B> AstNode<B> for TsArrayType<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsArrayType<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsArrayType<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsIndexedAccessType<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsIndexedAccessType<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsIndexedAccessType<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsIndexedAccessType<B> {}
impl<B> AstNode<B> for TsIndexedAccessType<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsIndexedAccessType<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsIndexedAccessType<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsTupleType<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsTupleType<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsTupleType<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsTupleType<B> {}
impl<B> AstNode<B> for TsTupleType<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsTupleType<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsTupleType<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsNamedTupleMember<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsNamedTupleMember<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsNamedTupleMember<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsNamedTupleMember<B> {}
impl<B> AstNode<B> for TsNamedTupleMember<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsNamedTupleMember<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsNamedTupleMember<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsOptionalType<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsOptionalType<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsOptionalType<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsOptionalType<B> {}
impl<B> AstNode<B> for TsOptionalType<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsOptionalType<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsOptionalType<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsRestType<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsRestType<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsRestType<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsRestType<B> {}
impl<B> AstNode<B> for TsRestType<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsRestType<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsRestType<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsJsDocNullableType<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsJsDocNullableType<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsJsDocNullableType<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsJsDocNullableType<B> {}
impl<B> AstNode<B> for TsJsDocNullableType<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsJsDocNullableType<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsJsDocNullableType<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsJsDocNonNullableType<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsJsDocNonNullableType<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsJsDocNonNullableType<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsJsDocNonNullableType<B> {}
impl<B> AstNode<B> for TsJsDocNonNullableType<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsJsDocNonNullableType<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsJsDocNonNullableType<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsJsDocUnknownType<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsJsDocUnknownType<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsJsDocUnknownType<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsJsDocUnknownType<B> {}
impl<B> AstNode<B> for TsJsDocUnknownType<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsJsDocUnknownType<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsJsDocUnknownType<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsUnionType<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsUnionType<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsUnionType<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsUnionType<B> {}
impl<B> AstNode<B> for TsUnionType<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsUnionType<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsUnionType<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsIntersectionType<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsIntersectionType<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsIntersectionType<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsIntersectionType<B> {}
impl<B> AstNode<B> for TsIntersectionType<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsIntersectionType<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsIntersectionType<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsConditionalType<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsConditionalType<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsConditionalType<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsConditionalType<B> {}
impl<B> AstNode<B> for TsConditionalType<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsConditionalType<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsConditionalType<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsInferType<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsInferType<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsInferType<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsInferType<B> {}
impl<B> AstNode<B> for TsInferType<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsInferType<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsInferType<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsTypeOperator<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsTypeOperator<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsTypeOperator<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsTypeOperator<B> {}
impl<B> AstNode<B> for TsTypeOperator<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsTypeOperator<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsTypeOperator<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsParenthesizedType<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsParenthesizedType<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsParenthesizedType<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsParenthesizedType<B> {}
impl<B> AstNode<B> for TsParenthesizedType<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsParenthesizedType<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsParenthesizedType<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsFunctionType<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsFunctionType<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsFunctionType<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsFunctionType<B> {}
impl<B> AstNode<B> for TsFunctionType<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsFunctionType<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsFunctionType<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsConstructorType<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsConstructorType<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsConstructorType<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsConstructorType<B> {}
impl<B> AstNode<B> for TsConstructorType<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsConstructorType<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsConstructorType<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsTypePredicate<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsTypePredicate<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsTypePredicate<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsTypePredicate<B> {}
impl<B> AstNode<B> for TsTypePredicate<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsTypePredicate<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsTypePredicate<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsTypeLiteral<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsTypeLiteral<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsTypeLiteral<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsTypeLiteral<B> {}
impl<B> AstNode<B> for TsTypeLiteral<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsTypeLiteral<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsTypeLiteral<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsMappedType<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsMappedType<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsMappedType<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsMappedType<B> {}
impl<B> AstNode<B> for TsMappedType<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsMappedType<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsMappedType<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsPropertySignature<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsPropertySignature<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsPropertySignature<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsPropertySignature<B> {}
impl<B> AstNode<B> for TsPropertySignature<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsPropertySignature<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsPropertySignature<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsMethodSignature<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsMethodSignature<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsMethodSignature<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsMethodSignature<B> {}
impl<B> AstNode<B> for TsMethodSignature<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsMethodSignature<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsMethodSignature<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsCallSignatureDeclaration<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsCallSignatureDeclaration<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsCallSignatureDeclaration<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsCallSignatureDeclaration<B> {}
impl<B> AstNode<B> for TsCallSignatureDeclaration<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsCallSignatureDeclaration<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsCallSignatureDeclaration<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsConstructSignatureDeclaration<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsConstructSignatureDeclaration<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsConstructSignatureDeclaration<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsConstructSignatureDeclaration<B> {}
impl<B> AstNode<B> for TsConstructSignatureDeclaration<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsConstructSignatureDeclaration<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsConstructSignatureDeclaration<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsIndexSignature<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsIndexSignature<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsIndexSignature<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsIndexSignature<B> {}
impl<B> AstNode<B> for TsIndexSignature<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsIndexSignature<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsIndexSignature<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsTypeAliasDeclaration<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsTypeAliasDeclaration<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsTypeAliasDeclaration<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsTypeAliasDeclaration<B> {}
impl<B> AstNode<B> for TsTypeAliasDeclaration<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsTypeAliasDeclaration<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsTypeAliasDeclaration<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsInterfaceDeclaration<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsInterfaceDeclaration<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsInterfaceDeclaration<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsInterfaceDeclaration<B> {}
impl<B> AstNode<B> for TsInterfaceDeclaration<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsInterfaceDeclaration<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsInterfaceDeclaration<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsInterfaceBody<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsInterfaceBody<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsInterfaceBody<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsInterfaceBody<B> {}
impl<B> AstNode<B> for TsInterfaceBody<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsInterfaceBody<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsInterfaceBody<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsInterfaceHeritage<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsInterfaceHeritage<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsInterfaceHeritage<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsInterfaceHeritage<B> {}
impl<B> AstNode<B> for TsInterfaceHeritage<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsInterfaceHeritage<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsInterfaceHeritage<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsClassImplements<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsClassImplements<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsClassImplements<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsClassImplements<B> {}
impl<B> AstNode<B> for TsClassImplements<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsClassImplements<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsClassImplements<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsEnumDeclaration<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsEnumDeclaration<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsEnumDeclaration<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsEnumDeclaration<B> {}
impl<B> AstNode<B> for TsEnumDeclaration<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsEnumDeclaration<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsEnumDeclaration<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsEnumBody<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsEnumBody<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsEnumBody<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsEnumBody<B> {}
impl<B> AstNode<B> for TsEnumBody<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsEnumBody<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsEnumBody<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsEnumMember<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsEnumMember<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsEnumMember<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsEnumMember<B> {}
impl<B> AstNode<B> for TsEnumMember<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsEnumMember<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsEnumMember<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsModuleDeclaration<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsModuleDeclaration<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsModuleDeclaration<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsModuleDeclaration<B> {}
impl<B> AstNode<B> for TsModuleDeclaration<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsModuleDeclaration<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsModuleDeclaration<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsModuleBlock<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsModuleBlock<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsModuleBlock<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsModuleBlock<B> {}
impl<B> AstNode<B> for TsModuleBlock<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsModuleBlock<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsModuleBlock<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsGlobalDeclaration<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsGlobalDeclaration<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsGlobalDeclaration<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsGlobalDeclaration<B> {}
impl<B> AstNode<B> for TsGlobalDeclaration<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsGlobalDeclaration<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsGlobalDeclaration<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsParameterProperty<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsParameterProperty<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsParameterProperty<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsParameterProperty<B> {}
impl<B> AstNode<B> for TsParameterProperty<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsParameterProperty<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsParameterProperty<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsThisParameter<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsThisParameter<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsThisParameter<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsThisParameter<B> {}
impl<B> AstNode<B> for TsThisParameter<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsThisParameter<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsThisParameter<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsAsExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsAsExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsAsExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsAsExpression<B> {}
impl<B> AstNode<B> for TsAsExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsAsExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsAsExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsSatisfiesExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsSatisfiesExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsSatisfiesExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsSatisfiesExpression<B> {}
impl<B> AstNode<B> for TsSatisfiesExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsSatisfiesExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsSatisfiesExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsTypeAssertion<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsTypeAssertion<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsTypeAssertion<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsTypeAssertion<B> {}
impl<B> AstNode<B> for TsTypeAssertion<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsTypeAssertion<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsTypeAssertion<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsNonNullExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsNonNullExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsNonNullExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsNonNullExpression<B> {}
impl<B> AstNode<B> for TsNonNullExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsNonNullExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsNonNullExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsInstantiationExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsInstantiationExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsInstantiationExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsInstantiationExpression<B> {}
impl<B> AstNode<B> for TsInstantiationExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsInstantiationExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsInstantiationExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsExportAssignment<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsExportAssignment<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsExportAssignment<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsExportAssignment<B> {}
impl<B> AstNode<B> for TsExportAssignment<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsExportAssignment<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsExportAssignment<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsNamespaceExportDeclaration<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsNamespaceExportDeclaration<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsNamespaceExportDeclaration<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsNamespaceExportDeclaration<B> {}
impl<B> AstNode<B> for TsNamespaceExportDeclaration<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsNamespaceExportDeclaration<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsNamespaceExportDeclaration<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsImportEqualsDeclaration<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsImportEqualsDeclaration<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsImportEqualsDeclaration<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsImportEqualsDeclaration<B> {}
impl<B> AstNode<B> for TsImportEqualsDeclaration<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsImportEqualsDeclaration<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsImportEqualsDeclaration<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsExternalModuleReference<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsExternalModuleReference<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsExternalModuleReference<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsExternalModuleReference<B> {}
impl<B> AstNode<B> for TsExternalModuleReference<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsExternalModuleReference<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsExternalModuleReference<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> TsIndexSignatureParameter<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<TsIndexSignatureParameter<B>> for NodeId<B> {
    #[inline]
    fn from(node: TsIndexSignatureParameter<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for TsIndexSignatureParameter<B> {}
impl<B> AstNode<B> for TsIndexSignatureParameter<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for TsIndexSignatureParameter<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for TsIndexSignatureParameter<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> JsxElementName<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<JsxElementName<B>> for NodeId<B> {
    #[inline]
    fn from(node: JsxElementName<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for JsxElementName<B> {}
impl<B> AstNode<B> for JsxElementName<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for JsxElementName<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for JsxElementName<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> JsxElementName<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn JsxIdentifier(node: JsxIdentifier<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn JsxNamespacedName(node: JsxNamespacedName<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn JsxMemberExpression(node: JsxMemberExpression<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> JsxMemberExpressionObject<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<JsxMemberExpressionObject<B>> for NodeId<B> {
    #[inline]
    fn from(node: JsxMemberExpressionObject<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for JsxMemberExpressionObject<B> {}
impl<B> AstNode<B> for JsxMemberExpressionObject<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for JsxMemberExpressionObject<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for JsxMemberExpressionObject<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> JsxMemberExpressionObject<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn JsxIdentifier(node: JsxIdentifier<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn JsxMemberExpression(node: JsxMemberExpression<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> JsxAttributeName<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<JsxAttributeName<B>> for NodeId<B> {
    #[inline]
    fn from(node: JsxAttributeName<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for JsxAttributeName<B> {}
impl<B> AstNode<B> for JsxAttributeName<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for JsxAttributeName<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for JsxAttributeName<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> JsxAttributeName<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn JsxIdentifier(node: JsxIdentifier<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn JsxNamespacedName(node: JsxNamespacedName<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> JsxAttributeItem<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<JsxAttributeItem<B>> for NodeId<B> {
    #[inline]
    fn from(node: JsxAttributeItem<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for JsxAttributeItem<B> {}
impl<B> AstNode<B> for JsxAttributeItem<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for JsxAttributeItem<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for JsxAttributeItem<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> JsxAttributeItem<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn JsxAttribute(node: JsxAttribute<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn JsxSpreadAttribute(node: JsxSpreadAttribute<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> JsxAttributeValue<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<JsxAttributeValue<B>> for NodeId<B> {
    #[inline]
    fn from(node: JsxAttributeValue<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for JsxAttributeValue<B> {}
impl<B> AstNode<B> for JsxAttributeValue<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for JsxAttributeValue<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for JsxAttributeValue<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> JsxAttributeValue<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn StringLiteral(node: StringLiteral<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn JsxExpressionContainer(node: JsxExpressionContainer<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn JsxElement(node: JsxElement<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn JsxFragment(node: JsxFragment<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> JsxExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<JsxExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: JsxExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for JsxExpression<B> {}
impl<B> AstNode<B> for JsxExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for JsxExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for JsxExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> JsxExpression<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn Expr(node: Expr<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn JsxEmptyExpression(node: JsxEmptyExpression<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> JsxChild<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<JsxChild<B>> for NodeId<B> {
    #[inline]
    fn from(node: JsxChild<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for JsxChild<B> {}
impl<B> AstNode<B> for JsxChild<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for JsxChild<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for JsxChild<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> JsxChild<B> {
    #[allow(non_snake_case)]
    #[inline]
    pub fn JsxText(node: JsxText<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn JsxExpressionContainer(node: JsxExpressionContainer<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn JsxSpreadChild(node: JsxSpreadChild<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn JsxElement(node: JsxElement<B>) -> Self {
        Self(node.node_id())
    }
    #[allow(non_snake_case)]
    #[inline]
    pub fn JsxFragment(node: JsxFragment<B>) -> Self {
        Self(node.node_id())
    }
}
impl<B> JsxElement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<JsxElement<B>> for NodeId<B> {
    #[inline]
    fn from(node: JsxElement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for JsxElement<B> {}
impl<B> AstNode<B> for JsxElement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for JsxElement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for JsxElement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> JsxOpeningElement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<JsxOpeningElement<B>> for NodeId<B> {
    #[inline]
    fn from(node: JsxOpeningElement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for JsxOpeningElement<B> {}
impl<B> AstNode<B> for JsxOpeningElement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for JsxOpeningElement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for JsxOpeningElement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> JsxClosingElement<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<JsxClosingElement<B>> for NodeId<B> {
    #[inline]
    fn from(node: JsxClosingElement<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for JsxClosingElement<B> {}
impl<B> AstNode<B> for JsxClosingElement<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for JsxClosingElement<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for JsxClosingElement<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> JsxFragment<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<JsxFragment<B>> for NodeId<B> {
    #[inline]
    fn from(node: JsxFragment<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for JsxFragment<B> {}
impl<B> AstNode<B> for JsxFragment<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for JsxFragment<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for JsxFragment<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> JsxOpeningFragment<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<JsxOpeningFragment<B>> for NodeId<B> {
    #[inline]
    fn from(node: JsxOpeningFragment<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for JsxOpeningFragment<B> {}
impl<B> AstNode<B> for JsxOpeningFragment<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for JsxOpeningFragment<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for JsxOpeningFragment<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> JsxClosingFragment<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<JsxClosingFragment<B>> for NodeId<B> {
    #[inline]
    fn from(node: JsxClosingFragment<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for JsxClosingFragment<B> {}
impl<B> AstNode<B> for JsxClosingFragment<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for JsxClosingFragment<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for JsxClosingFragment<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> JsxIdentifier<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<JsxIdentifier<B>> for NodeId<B> {
    #[inline]
    fn from(node: JsxIdentifier<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for JsxIdentifier<B> {}
impl<B> AstNode<B> for JsxIdentifier<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for JsxIdentifier<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for JsxIdentifier<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> JsxNamespacedName<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<JsxNamespacedName<B>> for NodeId<B> {
    #[inline]
    fn from(node: JsxNamespacedName<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for JsxNamespacedName<B> {}
impl<B> AstNode<B> for JsxNamespacedName<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for JsxNamespacedName<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for JsxNamespacedName<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> JsxMemberExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<JsxMemberExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: JsxMemberExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for JsxMemberExpression<B> {}
impl<B> AstNode<B> for JsxMemberExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for JsxMemberExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for JsxMemberExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> JsxAttribute<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<JsxAttribute<B>> for NodeId<B> {
    #[inline]
    fn from(node: JsxAttribute<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for JsxAttribute<B> {}
impl<B> AstNode<B> for JsxAttribute<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for JsxAttribute<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for JsxAttribute<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> JsxSpreadAttribute<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<JsxSpreadAttribute<B>> for NodeId<B> {
    #[inline]
    fn from(node: JsxSpreadAttribute<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for JsxSpreadAttribute<B> {}
impl<B> AstNode<B> for JsxSpreadAttribute<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for JsxSpreadAttribute<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for JsxSpreadAttribute<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> JsxExpressionContainer<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<JsxExpressionContainer<B>> for NodeId<B> {
    #[inline]
    fn from(node: JsxExpressionContainer<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for JsxExpressionContainer<B> {}
impl<B> AstNode<B> for JsxExpressionContainer<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for JsxExpressionContainer<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for JsxExpressionContainer<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> JsxEmptyExpression<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<JsxEmptyExpression<B>> for NodeId<B> {
    #[inline]
    fn from(node: JsxEmptyExpression<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for JsxEmptyExpression<B> {}
impl<B> AstNode<B> for JsxEmptyExpression<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for JsxEmptyExpression<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for JsxEmptyExpression<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> JsxText<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<JsxText<B>> for NodeId<B> {
    #[inline]
    fn from(node: JsxText<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for JsxText<B> {}
impl<B> AstNode<B> for JsxText<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for JsxText<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for JsxText<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<B> JsxSpreadChild<B> {
    #[inline]
    pub fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> From<JsxSpreadChild<B>> for NodeId<B> {
    #[inline]
    fn from(node: JsxSpreadChild<B>) -> Self {
        node.0
    }
}
impl<B> SealedAstNode for JsxSpreadChild<B> {}
impl<B> AstNode<B> for JsxSpreadChild<B> {
    #[inline]
    unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
        Self(node_id)
    }
    #[inline]
    fn node_id(self) -> NodeId<B> {
        self.0
    }
}
impl<B> GetSpan<B> for JsxSpreadChild<B> {
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        unsafe { ast.span_unchecked(self.0) }
    }
}
impl<B> SetSpan<B> for JsxSpreadChild<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        unsafe {
            ast.set_span_unchecked(self.0, span);
        }
    }
}
impl<'a, B> Ast<'a, B> {
    /// Returns the typed wrapper for the concrete node stored at `node_id`.
    #[inline]
    pub fn kind_data(&self, node_id: NodeId<B>) -> NodeKindData<B> {
        let kind = self.node_kind(node_id);
        let repr = AstEnumDataRepr { kind, node_id };
        unsafe { (&raw const repr).cast::<NodeKindData<B>>().read() }
    }
    #[inline]
    pub fn stmt_data(&self, node: Stmt<B>) -> StmtData<B> {
        match unsafe { self.node_kind_unchecked(node.0) } {
            NodeKind::BlockStatement => StmtData::BlockStatement(BlockStatement(node.0)),
            NodeKind::BreakStatement => StmtData::BreakStatement(BreakStatement(node.0)),
            NodeKind::ContinueStatement => StmtData::ContinueStatement(ContinueStatement(node.0)),
            NodeKind::DebuggerStatement => StmtData::DebuggerStatement(DebuggerStatement(node.0)),
            NodeKind::DoWhileStatement => StmtData::DoWhileStatement(DoWhileStatement(node.0)),
            NodeKind::EmptyStatement => StmtData::EmptyStatement(EmptyStatement(node.0)),
            NodeKind::ExpressionStatement => {
                StmtData::ExpressionStatement(ExpressionStatement(node.0))
            }
            NodeKind::ForInStatement => StmtData::ForInStatement(ForInStatement(node.0)),
            NodeKind::ForOfStatement => StmtData::ForOfStatement(ForOfStatement(node.0)),
            NodeKind::ForStatement => StmtData::ForStatement(ForStatement(node.0)),
            NodeKind::IfStatement => StmtData::IfStatement(IfStatement(node.0)),
            NodeKind::LabeledStatement => StmtData::LabeledStatement(LabeledStatement(node.0)),
            NodeKind::ReturnStatement => StmtData::ReturnStatement(ReturnStatement(node.0)),
            NodeKind::SwitchStatement => StmtData::SwitchStatement(SwitchStatement(node.0)),
            NodeKind::ThrowStatement => StmtData::ThrowStatement(ThrowStatement(node.0)),
            NodeKind::TryStatement => StmtData::TryStatement(TryStatement(node.0)),
            NodeKind::WhileStatement => StmtData::WhileStatement(WhileStatement(node.0)),
            NodeKind::WithStatement => StmtData::WithStatement(WithStatement(node.0)),
            NodeKind::VariableDeclaration => StmtData::Declaration(Decl(node.0)),
            NodeKind::Function => StmtData::Declaration(Decl(node.0)),
            NodeKind::Class => StmtData::Declaration(Decl(node.0)),
            NodeKind::TsFunction => StmtData::Declaration(Decl(node.0)),
            NodeKind::TsTypeAliasDeclaration => StmtData::Declaration(Decl(node.0)),
            NodeKind::TsInterfaceDeclaration => StmtData::Declaration(Decl(node.0)),
            NodeKind::TsEnumDeclaration => StmtData::Declaration(Decl(node.0)),
            NodeKind::TsModuleDeclaration => StmtData::Declaration(Decl(node.0)),
            NodeKind::TsGlobalDeclaration => StmtData::Declaration(Decl(node.0)),
            NodeKind::TsImportEqualsDeclaration => StmtData::Declaration(Decl(node.0)),
            NodeKind::ImportDeclaration => StmtData::ImportDeclaration(ImportDeclaration(node.0)),
            NodeKind::ExportNamedDeclaration => {
                StmtData::ExportNamedDeclaration(ExportNamedDeclaration(node.0))
            }
            NodeKind::ExportDefaultDeclaration => {
                StmtData::ExportDefaultDeclaration(ExportDefaultDeclaration(node.0))
            }
            NodeKind::ExportAllDeclaration => {
                StmtData::ExportAllDeclaration(ExportAllDeclaration(node.0))
            }
            NodeKind::TsExportAssignment => {
                StmtData::TsExportAssignment(TsExportAssignment(node.0))
            }
            NodeKind::TsNamespaceExportDeclaration => {
                StmtData::TsNamespaceExportDeclaration(TsNamespaceExportDeclaration(node.0))
            }
            _ => unsafe { std::hint::unreachable_unchecked() },
        }
    }
    #[inline]
    pub fn decl_data(&self, node: Decl<B>) -> DeclData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_decl());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe { (&raw const repr).cast::<DeclData<B>>().read() }
    }
    #[inline]
    pub fn expr_data(&self, node: Expr<B>) -> ExprData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_expr());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe { (&raw const repr).cast::<ExprData<B>>().read() }
    }
    #[inline]
    pub fn binding_pattern_data(&self, node: BindingPattern<B>) -> BindingPatternData<B> {
        match unsafe { self.node_kind_unchecked(node.0) } {
            NodeKind::BindingIdentifier => {
                BindingPatternData::BindingIdentifier(BindingIdentifier(node.0))
            }
            NodeKind::IdentifierReference => {
                BindingPatternData::SimpleAssignmentTarget(SimpleAssignmentTarget(node.0))
            }
            NodeKind::MemberExpression => {
                BindingPatternData::SimpleAssignmentTarget(SimpleAssignmentTarget(node.0))
            }
            NodeKind::TsAsExpression => {
                BindingPatternData::SimpleAssignmentTarget(SimpleAssignmentTarget(node.0))
            }
            NodeKind::TsSatisfiesExpression => {
                BindingPatternData::SimpleAssignmentTarget(SimpleAssignmentTarget(node.0))
            }
            NodeKind::TsTypeAssertion => {
                BindingPatternData::SimpleAssignmentTarget(SimpleAssignmentTarget(node.0))
            }
            NodeKind::TsNonNullExpression => {
                BindingPatternData::SimpleAssignmentTarget(SimpleAssignmentTarget(node.0))
            }
            NodeKind::AssignmentPattern => {
                BindingPatternData::AssignmentPattern(AssignmentPattern(node.0))
            }
            NodeKind::BindingRestElement => {
                BindingPatternData::BindingRestElement(BindingRestElement(node.0))
            }
            NodeKind::ArrayPattern => BindingPatternData::ArrayPattern(ArrayPattern(node.0)),
            NodeKind::ObjectPattern => BindingPatternData::ObjectPattern(ObjectPattern(node.0)),
            _ => unsafe { std::hint::unreachable_unchecked() },
        }
    }
    #[inline]
    pub fn assignment_target_data(&self, node: AssignmentTarget<B>) -> AssignmentTargetData<B> {
        match unsafe { self.node_kind_unchecked(node.0) } {
            NodeKind::IdentifierReference => {
                AssignmentTargetData::SimpleAssignmentTarget(SimpleAssignmentTarget(node.0))
            }
            NodeKind::MemberExpression => {
                AssignmentTargetData::SimpleAssignmentTarget(SimpleAssignmentTarget(node.0))
            }
            NodeKind::TsAsExpression => {
                AssignmentTargetData::SimpleAssignmentTarget(SimpleAssignmentTarget(node.0))
            }
            NodeKind::TsSatisfiesExpression => {
                AssignmentTargetData::SimpleAssignmentTarget(SimpleAssignmentTarget(node.0))
            }
            NodeKind::TsTypeAssertion => {
                AssignmentTargetData::SimpleAssignmentTarget(SimpleAssignmentTarget(node.0))
            }
            NodeKind::TsNonNullExpression => {
                AssignmentTargetData::SimpleAssignmentTarget(SimpleAssignmentTarget(node.0))
            }
            NodeKind::ArrayPattern => {
                AssignmentTargetData::ArrayAssignmentTarget(ArrayPattern(node.0))
            }
            NodeKind::ObjectPattern => {
                AssignmentTargetData::ObjectAssignmentTarget(ObjectPattern(node.0))
            }
            _ => unsafe { std::hint::unreachable_unchecked() },
        }
    }
    #[inline]
    pub fn simple_assignment_target_data(
        &self,
        node: SimpleAssignmentTarget<B>,
    ) -> SimpleAssignmentTargetData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_simple_assignment_target());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe {
            (&raw const repr)
                .cast::<SimpleAssignmentTargetData<B>>()
                .read()
        }
    }
    #[inline]
    pub fn property_key_data(&self, node: PropertyKey<B>) -> PropertyKeyData<B> {
        match unsafe { self.node_kind_unchecked(node.0) } {
            NodeKind::IdentifierName => PropertyKeyData::IdentifierName(IdentifierName(node.0)),
            NodeKind::IdentifierReference => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::ThisExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::Super => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::MetaProperty => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::StringLiteral => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::NumericLiteral => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::BigIntLiteral => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::BooleanLiteral => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::NullLiteral => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::RegExpLiteral => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::TemplateLiteral => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::BinaryExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::LogicalExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::UnaryExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::UpdateExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::AssignmentExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::ConditionalExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::SequenceExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::MemberExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::CallExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::ChainExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::NewExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::TaggedTemplateExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::ArrowFunctionExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::ArrayExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::ObjectExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::ParenthesizedExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::Function => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::Class => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::ImportExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::AwaitExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::YieldExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::PrivateIdentifier => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::TsAsExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::TsSatisfiesExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::TsTypeAssertion => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::TsNonNullExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::TsInstantiationExpression => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::JsxElement => PropertyKeyData::Expr(Expr(node.0)),
            NodeKind::JsxFragment => PropertyKeyData::Expr(Expr(node.0)),
            _ => unsafe { std::hint::unreachable_unchecked() },
        }
    }
    #[inline]
    pub fn module_export_name_data(&self, node: ModuleExportName<B>) -> ModuleExportNameData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_module_export_name());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe { (&raw const repr).cast::<ModuleExportNameData<B>>().read() }
    }
    #[inline]
    pub fn argument_data(&self, node: Argument<B>) -> ArgumentData<B> {
        match unsafe { self.node_kind_unchecked(node.0) } {
            NodeKind::IdentifierReference => ArgumentData::Expr(Expr(node.0)),
            NodeKind::ThisExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::Super => ArgumentData::Expr(Expr(node.0)),
            NodeKind::MetaProperty => ArgumentData::Expr(Expr(node.0)),
            NodeKind::StringLiteral => ArgumentData::Expr(Expr(node.0)),
            NodeKind::NumericLiteral => ArgumentData::Expr(Expr(node.0)),
            NodeKind::BigIntLiteral => ArgumentData::Expr(Expr(node.0)),
            NodeKind::BooleanLiteral => ArgumentData::Expr(Expr(node.0)),
            NodeKind::NullLiteral => ArgumentData::Expr(Expr(node.0)),
            NodeKind::RegExpLiteral => ArgumentData::Expr(Expr(node.0)),
            NodeKind::TemplateLiteral => ArgumentData::Expr(Expr(node.0)),
            NodeKind::BinaryExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::LogicalExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::UnaryExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::UpdateExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::AssignmentExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::ConditionalExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::SequenceExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::MemberExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::CallExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::ChainExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::NewExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::TaggedTemplateExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::ArrowFunctionExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::ArrayExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::ObjectExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::ParenthesizedExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::Function => ArgumentData::Expr(Expr(node.0)),
            NodeKind::Class => ArgumentData::Expr(Expr(node.0)),
            NodeKind::ImportExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::AwaitExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::YieldExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::PrivateIdentifier => ArgumentData::Expr(Expr(node.0)),
            NodeKind::TsAsExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::TsSatisfiesExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::TsTypeAssertion => ArgumentData::Expr(Expr(node.0)),
            NodeKind::TsNonNullExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::TsInstantiationExpression => ArgumentData::Expr(Expr(node.0)),
            NodeKind::JsxElement => ArgumentData::Expr(Expr(node.0)),
            NodeKind::JsxFragment => ArgumentData::Expr(Expr(node.0)),
            NodeKind::SpreadElement => ArgumentData::SpreadElement(SpreadElement(node.0)),
            _ => unsafe { std::hint::unreachable_unchecked() },
        }
    }
    #[inline]
    pub fn object_property_kind_data(
        &self,
        node: ObjectPropertyKind<B>,
    ) -> ObjectPropertyKindData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_object_property_kind());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe { (&raw const repr).cast::<ObjectPropertyKindData<B>>().read() }
    }
    #[inline]
    pub fn for_statement_init_data(&self, node: ForStatementInit<B>) -> ForStatementInitData<B> {
        match unsafe { self.node_kind_unchecked(node.0) } {
            NodeKind::VariableDeclaration => {
                ForStatementInitData::VariableDeclaration(VariableDeclaration(node.0))
            }
            NodeKind::IdentifierReference => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::ThisExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::Super => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::MetaProperty => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::StringLiteral => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::NumericLiteral => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::BigIntLiteral => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::BooleanLiteral => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::NullLiteral => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::RegExpLiteral => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::TemplateLiteral => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::BinaryExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::LogicalExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::UnaryExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::UpdateExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::AssignmentExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::ConditionalExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::SequenceExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::MemberExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::CallExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::ChainExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::NewExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::TaggedTemplateExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::ArrowFunctionExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::ArrayExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::ObjectExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::ParenthesizedExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::Function => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::Class => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::ImportExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::AwaitExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::YieldExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::PrivateIdentifier => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::TsAsExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::TsSatisfiesExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::TsTypeAssertion => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::TsNonNullExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::TsInstantiationExpression => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::JsxElement => ForStatementInitData::Expr(Expr(node.0)),
            NodeKind::JsxFragment => ForStatementInitData::Expr(Expr(node.0)),
            _ => unsafe { std::hint::unreachable_unchecked() },
        }
    }
    #[inline]
    pub fn for_statement_left_data(&self, node: ForStatementLeft<B>) -> ForStatementLeftData<B> {
        match unsafe { self.node_kind_unchecked(node.0) } {
            NodeKind::VariableDeclaration => {
                ForStatementLeftData::VariableDeclaration(VariableDeclaration(node.0))
            }
            NodeKind::IdentifierReference => {
                ForStatementLeftData::AssignmentTarget(AssignmentTarget(node.0))
            }
            NodeKind::MemberExpression => {
                ForStatementLeftData::AssignmentTarget(AssignmentTarget(node.0))
            }
            NodeKind::TsAsExpression => {
                ForStatementLeftData::AssignmentTarget(AssignmentTarget(node.0))
            }
            NodeKind::TsSatisfiesExpression => {
                ForStatementLeftData::AssignmentTarget(AssignmentTarget(node.0))
            }
            NodeKind::TsTypeAssertion => {
                ForStatementLeftData::AssignmentTarget(AssignmentTarget(node.0))
            }
            NodeKind::TsNonNullExpression => {
                ForStatementLeftData::AssignmentTarget(AssignmentTarget(node.0))
            }
            NodeKind::ArrayPattern => {
                ForStatementLeftData::AssignmentTarget(AssignmentTarget(node.0))
            }
            NodeKind::ObjectPattern => {
                ForStatementLeftData::AssignmentTarget(AssignmentTarget(node.0))
            }
            _ => unsafe { std::hint::unreachable_unchecked() },
        }
    }
    #[inline]
    pub fn arrow_function_body_data(&self, node: ArrowFunctionBody<B>) -> ArrowFunctionBodyData<B> {
        match unsafe { self.node_kind_unchecked(node.0) } {
            NodeKind::FunctionBody => ArrowFunctionBodyData::FunctionBody(FunctionBody(node.0)),
            NodeKind::IdentifierReference => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::ThisExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::Super => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::MetaProperty => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::StringLiteral => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::NumericLiteral => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::BigIntLiteral => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::BooleanLiteral => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::NullLiteral => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::RegExpLiteral => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::TemplateLiteral => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::BinaryExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::LogicalExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::UnaryExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::UpdateExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::AssignmentExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::ConditionalExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::SequenceExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::MemberExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::CallExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::ChainExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::NewExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::TaggedTemplateExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::ArrowFunctionExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::ArrayExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::ObjectExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::ParenthesizedExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::Function => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::Class => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::ImportExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::AwaitExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::YieldExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::PrivateIdentifier => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::TsAsExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::TsSatisfiesExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::TsTypeAssertion => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::TsNonNullExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::TsInstantiationExpression => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::JsxElement => ArrowFunctionBodyData::Expr(Expr(node.0)),
            NodeKind::JsxFragment => ArrowFunctionBodyData::Expr(Expr(node.0)),
            _ => unsafe { std::hint::unreachable_unchecked() },
        }
    }
    #[inline]
    pub fn formal_parameter_item_data(
        &self,
        node: FormalParameterItem<B>,
    ) -> FormalParameterItemData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_formal_parameter_item());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe {
            (&raw const repr)
                .cast::<FormalParameterItemData<B>>()
                .read()
        }
    }
    #[inline]
    pub fn formal_parameter_pattern_data(
        &self,
        node: FormalParameterPattern<B>,
    ) -> FormalParameterPatternData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_formal_parameter_pattern());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe {
            (&raw const repr)
                .cast::<FormalParameterPatternData<B>>()
                .read()
        }
    }
    #[inline]
    pub fn class_element_data(&self, node: ClassElement<B>) -> ClassElementData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_class_element());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe { (&raw const repr).cast::<ClassElementData<B>>().read() }
    }
    #[inline]
    pub fn import_declaration_specifier_data(
        &self,
        node: ImportDeclarationSpecifier<B>,
    ) -> ImportDeclarationSpecifierData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_import_declaration_specifier());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe {
            (&raw const repr)
                .cast::<ImportDeclarationSpecifierData<B>>()
                .read()
        }
    }
    #[inline]
    pub fn export_default_declaration_kind_data(
        &self,
        node: ExportDefaultDeclarationKind<B>,
    ) -> ExportDefaultDeclarationKindData<B> {
        match unsafe { self.node_kind_unchecked(node.0) } {
            NodeKind::IdentifierReference => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::ThisExpression => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::Super => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::MetaProperty => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::StringLiteral => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::NumericLiteral => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::BigIntLiteral => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::BooleanLiteral => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::NullLiteral => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::RegExpLiteral => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::TemplateLiteral => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::BinaryExpression => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::LogicalExpression => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::UnaryExpression => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::UpdateExpression => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::AssignmentExpression => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::ConditionalExpression => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::SequenceExpression => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::MemberExpression => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::CallExpression => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::ChainExpression => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::NewExpression => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::TaggedTemplateExpression => {
                ExportDefaultDeclarationKindData::Expr(Expr(node.0))
            }
            NodeKind::ArrowFunctionExpression => {
                ExportDefaultDeclarationKindData::Expr(Expr(node.0))
            }
            NodeKind::ArrayExpression => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::ObjectExpression => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::ParenthesizedExpression => {
                ExportDefaultDeclarationKindData::Expr(Expr(node.0))
            }
            NodeKind::Function => {
                let function = Function(node.0);
                if function.function_type(self) == FunctionType::FunctionDeclaration {
                    ExportDefaultDeclarationKindData::Function(function)
                } else {
                    ExportDefaultDeclarationKindData::Expr(Expr(node.0))
                }
            }
            NodeKind::Class => {
                let class = Class(node.0);
                if class.class_type(self) == ClassType::ClassDeclaration {
                    ExportDefaultDeclarationKindData::Class(class)
                } else {
                    ExportDefaultDeclarationKindData::Expr(Expr(node.0))
                }
            }
            NodeKind::ImportExpression => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::AwaitExpression => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::YieldExpression => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::PrivateIdentifier => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::TsAsExpression => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::TsSatisfiesExpression => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::TsTypeAssertion => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::TsNonNullExpression => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::TsInstantiationExpression => {
                ExportDefaultDeclarationKindData::Expr(Expr(node.0))
            }
            NodeKind::JsxElement => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::JsxFragment => ExportDefaultDeclarationKindData::Expr(Expr(node.0)),
            NodeKind::TsFunction => {
                ExportDefaultDeclarationKindData::TsFunction(TsFunction(node.0))
            }
            NodeKind::TsInterfaceDeclaration => {
                ExportDefaultDeclarationKindData::TsInterfaceDeclaration(TsInterfaceDeclaration(
                    node.0,
                ))
            }
            _ => unsafe { std::hint::unreachable_unchecked() },
        }
    }
    #[inline]
    pub fn ts_type_data(&self, node: TsType<B>) -> TsTypeData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_ts_type());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe { (&raw const repr).cast::<TsTypeData<B>>().read() }
    }
    #[inline]
    pub fn ts_type_name_data(&self, node: TsTypeName<B>) -> TsTypeNameData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_ts_type_name());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe { (&raw const repr).cast::<TsTypeNameData<B>>().read() }
    }
    #[inline]
    pub fn ts_qualified_name_left_data(
        &self,
        node: TsQualifiedNameLeft<B>,
    ) -> TsQualifiedNameLeftData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_ts_qualified_name_left());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe {
            (&raw const repr)
                .cast::<TsQualifiedNameLeftData<B>>()
                .read()
        }
    }
    #[inline]
    pub fn ts_import_type_qualifier_data(
        &self,
        node: TsImportTypeQualifier<B>,
    ) -> TsImportTypeQualifierData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_ts_import_type_qualifier());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe {
            (&raw const repr)
                .cast::<TsImportTypeQualifierData<B>>()
                .read()
        }
    }
    #[inline]
    pub fn ts_type_query_expr_name_data(
        &self,
        node: TsTypeQueryExprName<B>,
    ) -> TsTypeQueryExprNameData<B> {
        match unsafe { self.node_kind_unchecked(node.0) } {
            NodeKind::IdentifierReference => {
                TsTypeQueryExprNameData::TsTypeName(TsTypeName(node.0))
            }
            NodeKind::TsQualifiedName => TsTypeQueryExprNameData::TsTypeName(TsTypeName(node.0)),
            NodeKind::ThisExpression => {
                TsTypeQueryExprNameData::ThisExpression(ThisExpression(node.0))
            }
            NodeKind::TsImportType => TsTypeQueryExprNameData::TsImportType(TsImportType(node.0)),
            _ => unsafe { std::hint::unreachable_unchecked() },
        }
    }
    #[inline]
    pub fn ts_literal_data(&self, node: TsLiteral<B>) -> TsLiteralData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_ts_literal());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe { (&raw const repr).cast::<TsLiteralData<B>>().read() }
    }
    #[inline]
    pub fn ts_tuple_element_data(&self, node: TsTupleElement<B>) -> TsTupleElementData<B> {
        match unsafe { self.node_kind_unchecked(node.0) } {
            NodeKind::TsAnyKeyword => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsUnknownKeyword => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsNeverKeyword => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsVoidKeyword => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsNullKeyword => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsUndefinedKeyword => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsStringKeyword => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsNumberKeyword => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsBigIntKeyword => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsBooleanKeyword => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsSymbolKeyword => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsObjectKeyword => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsIntrinsicKeyword => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsThisType => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsTypeReference => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsTypeQuery => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsImportType => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsLiteralType => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsTemplateLiteralType => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsArrayType => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsIndexedAccessType => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsTupleType => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsOptionalType => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsRestType => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsJsDocNullableType => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsJsDocNonNullableType => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsJsDocUnknownType => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsUnionType => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsIntersectionType => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsConditionalType => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsInferType => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsTypeOperator => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsParenthesizedType => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsFunctionType => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsConstructorType => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsTypePredicate => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsTypeLiteral => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsMappedType => TsTupleElementData::TsType(TsType(node.0)),
            NodeKind::TsNamedTupleMember => {
                TsTupleElementData::TsNamedTupleMember(TsNamedTupleMember(node.0))
            }
            _ => unsafe { std::hint::unreachable_unchecked() },
        }
    }
    #[inline]
    pub fn ts_type_element_data(&self, node: TsTypeElement<B>) -> TsTypeElementData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_ts_type_element());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe { (&raw const repr).cast::<TsTypeElementData<B>>().read() }
    }
    #[inline]
    pub fn ts_type_predicate_name_data(
        &self,
        node: TsTypePredicateName<B>,
    ) -> TsTypePredicateNameData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_ts_type_predicate_name());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe {
            (&raw const repr)
                .cast::<TsTypePredicateNameData<B>>()
                .read()
        }
    }
    #[inline]
    pub fn ts_enum_member_name_data(&self, node: TsEnumMemberName<B>) -> TsEnumMemberNameData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_ts_enum_member_name());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe { (&raw const repr).cast::<TsEnumMemberNameData<B>>().read() }
    }
    #[inline]
    pub fn ts_module_name_data(&self, node: TsModuleName<B>) -> TsModuleNameData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_ts_module_name());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe { (&raw const repr).cast::<TsModuleNameData<B>>().read() }
    }
    #[inline]
    pub fn ts_module_body_data(&self, node: TsModuleBody<B>) -> TsModuleBodyData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_ts_module_body());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe { (&raw const repr).cast::<TsModuleBodyData<B>>().read() }
    }
    #[inline]
    pub fn ts_module_reference_data(&self, node: TsModuleReference<B>) -> TsModuleReferenceData<B> {
        match unsafe { self.node_kind_unchecked(node.0) } {
            NodeKind::IdentifierReference => TsModuleReferenceData::TsTypeName(TsTypeName(node.0)),
            NodeKind::TsQualifiedName => TsModuleReferenceData::TsTypeName(TsTypeName(node.0)),
            NodeKind::TsExternalModuleReference => {
                TsModuleReferenceData::TsExternalModuleReference(TsExternalModuleReference(node.0))
            }
            _ => unsafe { std::hint::unreachable_unchecked() },
        }
    }
    #[inline]
    pub fn jsx_element_name_data(&self, node: JsxElementName<B>) -> JsxElementNameData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_jsx_element_name());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe { (&raw const repr).cast::<JsxElementNameData<B>>().read() }
    }
    #[inline]
    pub fn jsx_member_expression_object_data(
        &self,
        node: JsxMemberExpressionObject<B>,
    ) -> JsxMemberExpressionObjectData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_jsx_member_expression_object());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe {
            (&raw const repr)
                .cast::<JsxMemberExpressionObjectData<B>>()
                .read()
        }
    }
    #[inline]
    pub fn jsx_attribute_name_data(&self, node: JsxAttributeName<B>) -> JsxAttributeNameData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_jsx_attribute_name());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe { (&raw const repr).cast::<JsxAttributeNameData<B>>().read() }
    }
    #[inline]
    pub fn jsx_attribute_item_data(&self, node: JsxAttributeItem<B>) -> JsxAttributeItemData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_jsx_attribute_item());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe { (&raw const repr).cast::<JsxAttributeItemData<B>>().read() }
    }
    #[inline]
    pub fn jsx_attribute_value_data(&self, node: JsxAttributeValue<B>) -> JsxAttributeValueData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_jsx_attribute_value());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe { (&raw const repr).cast::<JsxAttributeValueData<B>>().read() }
    }
    #[inline]
    pub fn jsx_expression_data(&self, node: JsxExpression<B>) -> JsxExpressionData<B> {
        match unsafe { self.node_kind_unchecked(node.0) } {
            NodeKind::IdentifierReference => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::ThisExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::Super => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::MetaProperty => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::StringLiteral => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::NumericLiteral => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::BigIntLiteral => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::BooleanLiteral => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::NullLiteral => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::RegExpLiteral => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::TemplateLiteral => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::BinaryExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::LogicalExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::UnaryExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::UpdateExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::AssignmentExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::ConditionalExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::SequenceExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::MemberExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::CallExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::ChainExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::NewExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::TaggedTemplateExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::ArrowFunctionExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::ArrayExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::ObjectExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::ParenthesizedExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::Function => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::Class => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::ImportExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::AwaitExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::YieldExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::PrivateIdentifier => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::TsAsExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::TsSatisfiesExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::TsTypeAssertion => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::TsNonNullExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::TsInstantiationExpression => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::JsxElement => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::JsxFragment => JsxExpressionData::Expr(Expr(node.0)),
            NodeKind::JsxEmptyExpression => {
                JsxExpressionData::JsxEmptyExpression(JsxEmptyExpression(node.0))
            }
            _ => unsafe { std::hint::unreachable_unchecked() },
        }
    }
    #[inline]
    pub fn jsx_child_data(&self, node: JsxChild<B>) -> JsxChildData<B> {
        let kind = unsafe { self.node_kind_unchecked(node.0) };
        debug_assert!(kind.is_jsx_child());
        let repr = AstEnumDataRepr {
            kind,
            node_id: node.0,
        };
        unsafe { (&raw const repr).cast::<JsxChildData<B>>().read() }
    }
}
