#![allow(unused, clippy::manual_map)]
#[cfg(not(all(target_arch = "wasm32", feature = "wasm_plugin")))]
mod native_impl {
    use crate::{Ast, CloneIn, ast::*};
    macro_rules! impl_clone_in_nodes {
        ($($name:ident),* $(,)?) => {
            $(impl < 'a, B > CloneIn < 'a, B > for $name < B > { type Cloned = $name < B
            >; #[inline] fn clone_in(& self, ast : & mut Ast < 'a, B >) -> Self::Cloned {
            $name (ast.clone_node_in(self.0)) } })*
        };
    }
    impl_clone_in_nodes!(
        Program,
        Stmt,
        Decl,
        Expr,
        BindingPattern,
        AssignmentTarget,
        SimpleAssignmentTarget,
        PropertyKey,
        ModuleExportName,
        Argument,
        ObjectPropertyKind,
        ForStatementInit,
        ForStatementLeft,
        ArrowFunctionBody,
        FormalParameterItem,
        FormalParameterPattern,
        ClassElement,
        ImportDeclarationSpecifier,
        ExportDefaultDeclarationKind,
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
        TsType,
        TsTypeName,
        TsQualifiedNameLeft,
        TsImportTypeQualifier,
        TsTypeQueryExprName,
        TsLiteral,
        TsTupleElement,
        TsTypeElement,
        TsTypePredicateName,
        TsEnumMemberName,
        TsModuleName,
        TsModuleBody,
        TsModuleReference,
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
        JsxElementName,
        JsxMemberExpressionObject,
        JsxAttributeName,
        JsxAttributeItem,
        JsxAttributeValue,
        JsxExpression,
        JsxChild,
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
        JsxSpreadChild
    );
}
#[cfg(all(target_arch = "wasm32", feature = "wasm_plugin"))]
mod wasm_impl {
    use crate::{Ast, CloneIn, GetSpan, NodeKind, ast::*, handle::*};
    impl<'a, B> CloneIn<'a, B> for Program<B> {
        type Cloned = Program<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let directives = self.directives(ast).clone_in(ast);
            let body = self.body(ast).clone_in(ast);
            let hashbang = self.hashbang(ast).clone_in(ast);
            ast.program(span, directives, body, hashbang)
        }
    }
    impl<'a, B> CloneIn<'a, B> for Stmt<B> {
        type Cloned = Stmt<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::BlockStatement => {
                    Self::BlockStatement(BlockStatement(self.0).clone_in(ast))
                }
                NodeKind::BreakStatement => {
                    Self::BreakStatement(BreakStatement(self.0).clone_in(ast))
                }
                NodeKind::ContinueStatement => {
                    Self::ContinueStatement(ContinueStatement(self.0).clone_in(ast))
                }
                NodeKind::DebuggerStatement => {
                    Self::DebuggerStatement(DebuggerStatement(self.0).clone_in(ast))
                }
                NodeKind::DoWhileStatement => {
                    Self::DoWhileStatement(DoWhileStatement(self.0).clone_in(ast))
                }
                NodeKind::EmptyStatement => {
                    Self::EmptyStatement(EmptyStatement(self.0).clone_in(ast))
                }
                NodeKind::ExpressionStatement => {
                    Self::ExpressionStatement(ExpressionStatement(self.0).clone_in(ast))
                }
                NodeKind::ForInStatement => {
                    Self::ForInStatement(ForInStatement(self.0).clone_in(ast))
                }
                NodeKind::ForOfStatement => {
                    Self::ForOfStatement(ForOfStatement(self.0).clone_in(ast))
                }
                NodeKind::ForStatement => Self::ForStatement(ForStatement(self.0).clone_in(ast)),
                NodeKind::IfStatement => Self::IfStatement(IfStatement(self.0).clone_in(ast)),
                NodeKind::LabeledStatement => {
                    Self::LabeledStatement(LabeledStatement(self.0).clone_in(ast))
                }
                NodeKind::ReturnStatement => {
                    Self::ReturnStatement(ReturnStatement(self.0).clone_in(ast))
                }
                NodeKind::SwitchStatement => {
                    Self::SwitchStatement(SwitchStatement(self.0).clone_in(ast))
                }
                NodeKind::ThrowStatement => {
                    Self::ThrowStatement(ThrowStatement(self.0).clone_in(ast))
                }
                NodeKind::TryStatement => Self::TryStatement(TryStatement(self.0).clone_in(ast)),
                NodeKind::WhileStatement => {
                    Self::WhileStatement(WhileStatement(self.0).clone_in(ast))
                }
                NodeKind::WithStatement => Self::WithStatement(WithStatement(self.0).clone_in(ast)),
                NodeKind::VariableDeclaration
                | NodeKind::Function
                | NodeKind::Class
                | NodeKind::TsFunction
                | NodeKind::TsTypeAliasDeclaration
                | NodeKind::TsInterfaceDeclaration
                | NodeKind::TsEnumDeclaration
                | NodeKind::TsModuleDeclaration
                | NodeKind::TsGlobalDeclaration
                | NodeKind::TsImportEqualsDeclaration => {
                    Self::Declaration(Decl(self.0).clone_in(ast))
                }
                NodeKind::ImportDeclaration => {
                    Self::ImportDeclaration(ImportDeclaration(self.0).clone_in(ast))
                }
                NodeKind::ExportNamedDeclaration => {
                    Self::ExportNamedDeclaration(ExportNamedDeclaration(self.0).clone_in(ast))
                }
                NodeKind::ExportDefaultDeclaration => {
                    Self::ExportDefaultDeclaration(ExportDefaultDeclaration(self.0).clone_in(ast))
                }
                NodeKind::ExportAllDeclaration => {
                    Self::ExportAllDeclaration(ExportAllDeclaration(self.0).clone_in(ast))
                }
                NodeKind::TsExportAssignment => {
                    Self::TsExportAssignment(TsExportAssignment(self.0).clone_in(ast))
                }
                NodeKind::TsNamespaceExportDeclaration => Self::TsNamespaceExportDeclaration(
                    TsNamespaceExportDeclaration(self.0).clone_in(ast),
                ),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for Decl<B> {
        type Cloned = Decl<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::VariableDeclaration => {
                    Self::VariableDeclaration(VariableDeclaration(self.0).clone_in(ast))
                }
                NodeKind::Function => Self::Function(Function(self.0).clone_in(ast)),
                NodeKind::Class => Self::Class(Class(self.0).clone_in(ast)),
                NodeKind::TsFunction => Self::TsFunction(TsFunction(self.0).clone_in(ast)),
                NodeKind::TsTypeAliasDeclaration => {
                    Self::TsTypeAliasDeclaration(TsTypeAliasDeclaration(self.0).clone_in(ast))
                }
                NodeKind::TsInterfaceDeclaration => {
                    Self::TsInterfaceDeclaration(TsInterfaceDeclaration(self.0).clone_in(ast))
                }
                NodeKind::TsEnumDeclaration => {
                    Self::TsEnumDeclaration(TsEnumDeclaration(self.0).clone_in(ast))
                }
                NodeKind::TsModuleDeclaration => {
                    Self::TsModuleDeclaration(TsModuleDeclaration(self.0).clone_in(ast))
                }
                NodeKind::TsGlobalDeclaration => {
                    Self::TsGlobalDeclaration(TsGlobalDeclaration(self.0).clone_in(ast))
                }
                NodeKind::TsImportEqualsDeclaration => {
                    Self::TsImportEqualsDeclaration(TsImportEqualsDeclaration(self.0).clone_in(ast))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for Expr<B> {
        type Cloned = Expr<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierReference => {
                    Self::IdentifierReference(IdentifierReference(self.0).clone_in(ast))
                }
                NodeKind::ThisExpression => {
                    Self::ThisExpression(ThisExpression(self.0).clone_in(ast))
                }
                NodeKind::Super => Self::Super(Super(self.0).clone_in(ast)),
                NodeKind::MetaProperty => Self::MetaProperty(MetaProperty(self.0).clone_in(ast)),
                NodeKind::StringLiteral => Self::StringLiteral(StringLiteral(self.0).clone_in(ast)),
                NodeKind::NumericLiteral => {
                    Self::NumericLiteral(NumericLiteral(self.0).clone_in(ast))
                }
                NodeKind::BigIntLiteral => Self::BigIntLiteral(BigIntLiteral(self.0).clone_in(ast)),
                NodeKind::BooleanLiteral => {
                    Self::BooleanLiteral(BooleanLiteral(self.0).clone_in(ast))
                }
                NodeKind::NullLiteral => Self::NullLiteral(NullLiteral(self.0).clone_in(ast)),
                NodeKind::RegExpLiteral => Self::RegExpLiteral(RegExpLiteral(self.0).clone_in(ast)),
                NodeKind::TemplateLiteral => {
                    Self::TemplateLiteral(TemplateLiteral(self.0).clone_in(ast))
                }
                NodeKind::BinaryExpression => {
                    Self::BinaryExpression(BinaryExpression(self.0).clone_in(ast))
                }
                NodeKind::LogicalExpression => {
                    Self::LogicalExpression(LogicalExpression(self.0).clone_in(ast))
                }
                NodeKind::UnaryExpression => {
                    Self::UnaryExpression(UnaryExpression(self.0).clone_in(ast))
                }
                NodeKind::UpdateExpression => {
                    Self::UpdateExpression(UpdateExpression(self.0).clone_in(ast))
                }
                NodeKind::AssignmentExpression => {
                    Self::AssignmentExpression(AssignmentExpression(self.0).clone_in(ast))
                }
                NodeKind::ConditionalExpression => {
                    Self::ConditionalExpression(ConditionalExpression(self.0).clone_in(ast))
                }
                NodeKind::SequenceExpression => {
                    Self::SequenceExpression(SequenceExpression(self.0).clone_in(ast))
                }
                NodeKind::MemberExpression => {
                    Self::MemberExpression(MemberExpression(self.0).clone_in(ast))
                }
                NodeKind::CallExpression => {
                    Self::CallExpression(CallExpression(self.0).clone_in(ast))
                }
                NodeKind::ChainExpression => {
                    Self::ChainExpression(ChainExpression(self.0).clone_in(ast))
                }
                NodeKind::NewExpression => Self::NewExpression(NewExpression(self.0).clone_in(ast)),
                NodeKind::TaggedTemplateExpression => {
                    Self::TaggedTemplateExpression(TaggedTemplateExpression(self.0).clone_in(ast))
                }
                NodeKind::ArrowFunctionExpression => {
                    Self::ArrowFunctionExpression(ArrowFunctionExpression(self.0).clone_in(ast))
                }
                NodeKind::ArrayExpression => {
                    Self::ArrayExpression(ArrayExpression(self.0).clone_in(ast))
                }
                NodeKind::ObjectExpression => {
                    Self::ObjectExpression(ObjectExpression(self.0).clone_in(ast))
                }
                NodeKind::ParenthesizedExpression => {
                    Self::ParenthesizedExpression(ParenthesizedExpression(self.0).clone_in(ast))
                }
                NodeKind::Function => Self::Function(Function(self.0).clone_in(ast)),
                NodeKind::Class => Self::Class(Class(self.0).clone_in(ast)),
                NodeKind::ImportExpression => {
                    Self::ImportExpression(ImportExpression(self.0).clone_in(ast))
                }
                NodeKind::AwaitExpression => {
                    Self::AwaitExpression(AwaitExpression(self.0).clone_in(ast))
                }
                NodeKind::YieldExpression => {
                    Self::YieldExpression(YieldExpression(self.0).clone_in(ast))
                }
                NodeKind::PrivateIdentifier => {
                    Self::PrivateIdentifier(PrivateIdentifier(self.0).clone_in(ast))
                }
                NodeKind::TsAsExpression => {
                    Self::TsAsExpression(TsAsExpression(self.0).clone_in(ast))
                }
                NodeKind::TsSatisfiesExpression => {
                    Self::TsSatisfiesExpression(TsSatisfiesExpression(self.0).clone_in(ast))
                }
                NodeKind::TsTypeAssertion => {
                    Self::TsTypeAssertion(TsTypeAssertion(self.0).clone_in(ast))
                }
                NodeKind::TsNonNullExpression => {
                    Self::TsNonNullExpression(TsNonNullExpression(self.0).clone_in(ast))
                }
                NodeKind::TsInstantiationExpression => {
                    Self::TsInstantiationExpression(TsInstantiationExpression(self.0).clone_in(ast))
                }
                NodeKind::JsxElement => Self::JsxElement(JsxElement(self.0).clone_in(ast)),
                NodeKind::JsxFragment => Self::JsxFragment(JsxFragment(self.0).clone_in(ast)),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for BindingPattern<B> {
        type Cloned = BindingPattern<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::BindingIdentifier => {
                    Self::BindingIdentifier(BindingIdentifier(self.0).clone_in(ast))
                }
                NodeKind::IdentifierReference
                | NodeKind::MemberExpression
                | NodeKind::TsAsExpression
                | NodeKind::TsSatisfiesExpression
                | NodeKind::TsTypeAssertion
                | NodeKind::TsNonNullExpression => {
                    Self::SimpleAssignmentTarget(SimpleAssignmentTarget(self.0).clone_in(ast))
                }
                NodeKind::AssignmentPattern => {
                    Self::AssignmentPattern(AssignmentPattern(self.0).clone_in(ast))
                }
                NodeKind::BindingRestElement => {
                    Self::BindingRestElement(BindingRestElement(self.0).clone_in(ast))
                }
                NodeKind::ArrayPattern => Self::ArrayPattern(ArrayPattern(self.0).clone_in(ast)),
                NodeKind::ObjectPattern => Self::ObjectPattern(ObjectPattern(self.0).clone_in(ast)),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for AssignmentTarget<B> {
        type Cloned = AssignmentTarget<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierReference
                | NodeKind::MemberExpression
                | NodeKind::TsAsExpression
                | NodeKind::TsSatisfiesExpression
                | NodeKind::TsTypeAssertion
                | NodeKind::TsNonNullExpression => {
                    Self::SimpleAssignmentTarget(SimpleAssignmentTarget(self.0).clone_in(ast))
                }
                NodeKind::ArrayPattern => {
                    Self::ArrayAssignmentTarget(ArrayPattern(self.0).clone_in(ast))
                }
                NodeKind::ObjectPattern => {
                    Self::ObjectAssignmentTarget(ObjectPattern(self.0).clone_in(ast))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for SimpleAssignmentTarget<B> {
        type Cloned = SimpleAssignmentTarget<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierReference => {
                    Self::IdentifierReference(IdentifierReference(self.0).clone_in(ast))
                }
                NodeKind::MemberExpression => {
                    Self::MemberExpression(MemberExpression(self.0).clone_in(ast))
                }
                NodeKind::TsAsExpression => {
                    Self::TsAsExpression(TsAsExpression(self.0).clone_in(ast))
                }
                NodeKind::TsSatisfiesExpression => {
                    Self::TsSatisfiesExpression(TsSatisfiesExpression(self.0).clone_in(ast))
                }
                NodeKind::TsTypeAssertion => {
                    Self::TsTypeAssertion(TsTypeAssertion(self.0).clone_in(ast))
                }
                NodeKind::TsNonNullExpression => {
                    Self::TsNonNullExpression(TsNonNullExpression(self.0).clone_in(ast))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for PropertyKey<B> {
        type Cloned = PropertyKey<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierName => {
                    Self::IdentifierName(IdentifierName(self.0).clone_in(ast))
                }
                NodeKind::IdentifierReference
                | NodeKind::ThisExpression
                | NodeKind::Super
                | NodeKind::MetaProperty
                | NodeKind::StringLiteral
                | NodeKind::NumericLiteral
                | NodeKind::BigIntLiteral
                | NodeKind::BooleanLiteral
                | NodeKind::NullLiteral
                | NodeKind::RegExpLiteral
                | NodeKind::TemplateLiteral
                | NodeKind::BinaryExpression
                | NodeKind::LogicalExpression
                | NodeKind::UnaryExpression
                | NodeKind::UpdateExpression
                | NodeKind::AssignmentExpression
                | NodeKind::ConditionalExpression
                | NodeKind::SequenceExpression
                | NodeKind::MemberExpression
                | NodeKind::CallExpression
                | NodeKind::ChainExpression
                | NodeKind::NewExpression
                | NodeKind::TaggedTemplateExpression
                | NodeKind::ArrowFunctionExpression
                | NodeKind::ArrayExpression
                | NodeKind::ObjectExpression
                | NodeKind::ParenthesizedExpression
                | NodeKind::Function
                | NodeKind::Class
                | NodeKind::ImportExpression
                | NodeKind::AwaitExpression
                | NodeKind::YieldExpression
                | NodeKind::PrivateIdentifier
                | NodeKind::TsAsExpression
                | NodeKind::TsSatisfiesExpression
                | NodeKind::TsTypeAssertion
                | NodeKind::TsNonNullExpression
                | NodeKind::TsInstantiationExpression
                | NodeKind::JsxElement
                | NodeKind::JsxFragment => Self::Expr(Expr(self.0).clone_in(ast)),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for ModuleExportName<B> {
        type Cloned = ModuleExportName<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierName => {
                    Self::IdentifierName(IdentifierName(self.0).clone_in(ast))
                }
                NodeKind::StringLiteral => Self::StringLiteral(StringLiteral(self.0).clone_in(ast)),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for Argument<B> {
        type Cloned = Argument<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierReference
                | NodeKind::ThisExpression
                | NodeKind::Super
                | NodeKind::MetaProperty
                | NodeKind::StringLiteral
                | NodeKind::NumericLiteral
                | NodeKind::BigIntLiteral
                | NodeKind::BooleanLiteral
                | NodeKind::NullLiteral
                | NodeKind::RegExpLiteral
                | NodeKind::TemplateLiteral
                | NodeKind::BinaryExpression
                | NodeKind::LogicalExpression
                | NodeKind::UnaryExpression
                | NodeKind::UpdateExpression
                | NodeKind::AssignmentExpression
                | NodeKind::ConditionalExpression
                | NodeKind::SequenceExpression
                | NodeKind::MemberExpression
                | NodeKind::CallExpression
                | NodeKind::ChainExpression
                | NodeKind::NewExpression
                | NodeKind::TaggedTemplateExpression
                | NodeKind::ArrowFunctionExpression
                | NodeKind::ArrayExpression
                | NodeKind::ObjectExpression
                | NodeKind::ParenthesizedExpression
                | NodeKind::Function
                | NodeKind::Class
                | NodeKind::ImportExpression
                | NodeKind::AwaitExpression
                | NodeKind::YieldExpression
                | NodeKind::PrivateIdentifier
                | NodeKind::TsAsExpression
                | NodeKind::TsSatisfiesExpression
                | NodeKind::TsTypeAssertion
                | NodeKind::TsNonNullExpression
                | NodeKind::TsInstantiationExpression
                | NodeKind::JsxElement
                | NodeKind::JsxFragment => Self::Expr(Expr(self.0).clone_in(ast)),
                NodeKind::SpreadElement => Self::SpreadElement(SpreadElement(self.0).clone_in(ast)),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for ObjectPropertyKind<B> {
        type Cloned = ObjectPropertyKind<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::ObjectProperty => {
                    Self::ObjectProperty(ObjectProperty(self.0).clone_in(ast))
                }
                NodeKind::SpreadElement => Self::SpreadElement(SpreadElement(self.0).clone_in(ast)),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for ForStatementInit<B> {
        type Cloned = ForStatementInit<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::VariableDeclaration => {
                    Self::VariableDeclaration(VariableDeclaration(self.0).clone_in(ast))
                }
                NodeKind::IdentifierReference
                | NodeKind::ThisExpression
                | NodeKind::Super
                | NodeKind::MetaProperty
                | NodeKind::StringLiteral
                | NodeKind::NumericLiteral
                | NodeKind::BigIntLiteral
                | NodeKind::BooleanLiteral
                | NodeKind::NullLiteral
                | NodeKind::RegExpLiteral
                | NodeKind::TemplateLiteral
                | NodeKind::BinaryExpression
                | NodeKind::LogicalExpression
                | NodeKind::UnaryExpression
                | NodeKind::UpdateExpression
                | NodeKind::AssignmentExpression
                | NodeKind::ConditionalExpression
                | NodeKind::SequenceExpression
                | NodeKind::MemberExpression
                | NodeKind::CallExpression
                | NodeKind::ChainExpression
                | NodeKind::NewExpression
                | NodeKind::TaggedTemplateExpression
                | NodeKind::ArrowFunctionExpression
                | NodeKind::ArrayExpression
                | NodeKind::ObjectExpression
                | NodeKind::ParenthesizedExpression
                | NodeKind::Function
                | NodeKind::Class
                | NodeKind::ImportExpression
                | NodeKind::AwaitExpression
                | NodeKind::YieldExpression
                | NodeKind::PrivateIdentifier
                | NodeKind::TsAsExpression
                | NodeKind::TsSatisfiesExpression
                | NodeKind::TsTypeAssertion
                | NodeKind::TsNonNullExpression
                | NodeKind::TsInstantiationExpression
                | NodeKind::JsxElement
                | NodeKind::JsxFragment => Self::Expr(Expr(self.0).clone_in(ast)),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for ForStatementLeft<B> {
        type Cloned = ForStatementLeft<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::VariableDeclaration => {
                    Self::VariableDeclaration(VariableDeclaration(self.0).clone_in(ast))
                }
                NodeKind::IdentifierReference
                | NodeKind::MemberExpression
                | NodeKind::TsAsExpression
                | NodeKind::TsSatisfiesExpression
                | NodeKind::TsTypeAssertion
                | NodeKind::TsNonNullExpression
                | NodeKind::ArrayPattern
                | NodeKind::ObjectPattern => {
                    Self::AssignmentTarget(AssignmentTarget(self.0).clone_in(ast))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for ArrowFunctionBody<B> {
        type Cloned = ArrowFunctionBody<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::FunctionBody => Self::FunctionBody(FunctionBody(self.0).clone_in(ast)),
                NodeKind::IdentifierReference
                | NodeKind::ThisExpression
                | NodeKind::Super
                | NodeKind::MetaProperty
                | NodeKind::StringLiteral
                | NodeKind::NumericLiteral
                | NodeKind::BigIntLiteral
                | NodeKind::BooleanLiteral
                | NodeKind::NullLiteral
                | NodeKind::RegExpLiteral
                | NodeKind::TemplateLiteral
                | NodeKind::BinaryExpression
                | NodeKind::LogicalExpression
                | NodeKind::UnaryExpression
                | NodeKind::UpdateExpression
                | NodeKind::AssignmentExpression
                | NodeKind::ConditionalExpression
                | NodeKind::SequenceExpression
                | NodeKind::MemberExpression
                | NodeKind::CallExpression
                | NodeKind::ChainExpression
                | NodeKind::NewExpression
                | NodeKind::TaggedTemplateExpression
                | NodeKind::ArrowFunctionExpression
                | NodeKind::ArrayExpression
                | NodeKind::ObjectExpression
                | NodeKind::ParenthesizedExpression
                | NodeKind::Function
                | NodeKind::Class
                | NodeKind::ImportExpression
                | NodeKind::AwaitExpression
                | NodeKind::YieldExpression
                | NodeKind::PrivateIdentifier
                | NodeKind::TsAsExpression
                | NodeKind::TsSatisfiesExpression
                | NodeKind::TsTypeAssertion
                | NodeKind::TsNonNullExpression
                | NodeKind::TsInstantiationExpression
                | NodeKind::JsxElement
                | NodeKind::JsxFragment => Self::Expr(Expr(self.0).clone_in(ast)),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for FormalParameterItem<B> {
        type Cloned = FormalParameterItem<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::FormalParameter => {
                    Self::FormalParameter(FormalParameter(self.0).clone_in(ast))
                }
                NodeKind::TsParameterProperty => {
                    Self::TsParameterProperty(TsParameterProperty(self.0).clone_in(ast))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for FormalParameterPattern<B> {
        type Cloned = FormalParameterPattern<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::BindingIdentifier => {
                    Self::BindingIdentifier(BindingIdentifier(self.0).clone_in(ast))
                }
                NodeKind::ArrayPattern => Self::ArrayPattern(ArrayPattern(self.0).clone_in(ast)),
                NodeKind::ObjectPattern => Self::ObjectPattern(ObjectPattern(self.0).clone_in(ast)),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for ClassElement<B> {
        type Cloned = ClassElement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::MethodDefinition => {
                    Self::MethodDefinition(MethodDefinition(self.0).clone_in(ast))
                }
                NodeKind::PropertyDefinition => {
                    Self::PropertyDefinition(PropertyDefinition(self.0).clone_in(ast))
                }
                NodeKind::StaticBlock => Self::StaticBlock(StaticBlock(self.0).clone_in(ast)),
                NodeKind::TsMethodDefinition => {
                    Self::TsMethodDefinition(TsMethodDefinition(self.0).clone_in(ast))
                }
                NodeKind::TsIndexSignature => {
                    Self::TsIndexSignature(TsIndexSignature(self.0).clone_in(ast))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for ImportDeclarationSpecifier<B> {
        type Cloned = ImportDeclarationSpecifier<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::ImportSpecifier => {
                    Self::ImportSpecifier(ImportSpecifier(self.0).clone_in(ast))
                }
                NodeKind::ImportDefaultSpecifier => {
                    Self::ImportDefaultSpecifier(ImportDefaultSpecifier(self.0).clone_in(ast))
                }
                NodeKind::ImportNamespaceSpecifier => {
                    Self::ImportNamespaceSpecifier(ImportNamespaceSpecifier(self.0).clone_in(ast))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for ExportDefaultDeclarationKind<B> {
        type Cloned = ExportDefaultDeclarationKind<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::Function => {
                    let concrete = Function(self.0);
                    if concrete.function_type(ast) == FunctionType::FunctionDeclaration {
                        Self::Function(concrete.clone_in(ast))
                    } else {
                        Self::Expr(Expr(self.0).clone_in(ast))
                    }
                }
                NodeKind::Class => {
                    let concrete = Class(self.0);
                    if concrete.class_type(ast) == ClassType::ClassDeclaration {
                        Self::Class(concrete.clone_in(ast))
                    } else {
                        Self::Expr(Expr(self.0).clone_in(ast))
                    }
                }
                NodeKind::IdentifierReference
                | NodeKind::ThisExpression
                | NodeKind::Super
                | NodeKind::MetaProperty
                | NodeKind::StringLiteral
                | NodeKind::NumericLiteral
                | NodeKind::BigIntLiteral
                | NodeKind::BooleanLiteral
                | NodeKind::NullLiteral
                | NodeKind::RegExpLiteral
                | NodeKind::TemplateLiteral
                | NodeKind::BinaryExpression
                | NodeKind::LogicalExpression
                | NodeKind::UnaryExpression
                | NodeKind::UpdateExpression
                | NodeKind::AssignmentExpression
                | NodeKind::ConditionalExpression
                | NodeKind::SequenceExpression
                | NodeKind::MemberExpression
                | NodeKind::CallExpression
                | NodeKind::ChainExpression
                | NodeKind::NewExpression
                | NodeKind::TaggedTemplateExpression
                | NodeKind::ArrowFunctionExpression
                | NodeKind::ArrayExpression
                | NodeKind::ObjectExpression
                | NodeKind::ParenthesizedExpression
                | NodeKind::ImportExpression
                | NodeKind::AwaitExpression
                | NodeKind::YieldExpression
                | NodeKind::PrivateIdentifier
                | NodeKind::TsAsExpression
                | NodeKind::TsSatisfiesExpression
                | NodeKind::TsTypeAssertion
                | NodeKind::TsNonNullExpression
                | NodeKind::TsInstantiationExpression
                | NodeKind::JsxElement
                | NodeKind::JsxFragment => Self::Expr(Expr(self.0).clone_in(ast)),
                NodeKind::TsFunction => Self::TsFunction(TsFunction(self.0).clone_in(ast)),
                NodeKind::TsInterfaceDeclaration => {
                    Self::TsInterfaceDeclaration(TsInterfaceDeclaration(self.0).clone_in(ast))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for Super<B> {
        type Cloned = Super<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            ast.super_(span)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ThisExpression<B> {
        type Cloned = ThisExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            ast.this_expression(span)
        }
    }
    impl<'a, B> CloneIn<'a, B> for StringLiteral<B> {
        type Cloned = StringLiteral<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let value = self.value(ast).clone_in(ast);
            let raw = self.raw(ast).clone_in(ast);
            ast.string_literal(span, value, raw)
        }
    }
    impl<'a, B> CloneIn<'a, B> for NumericLiteral<B> {
        type Cloned = NumericLiteral<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let value = self.value(ast).clone_in(ast);
            let raw = self.raw(ast).clone_in(ast);
            ast.numeric_literal(span, value, raw)
        }
    }
    impl<'a, B> CloneIn<'a, B> for BigIntLiteral<B> {
        type Cloned = BigIntLiteral<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let raw = self.raw(ast).clone_in(ast);
            ast.big_int_literal(span, raw)
        }
    }
    impl<'a, B> CloneIn<'a, B> for BooleanLiteral<B> {
        type Cloned = BooleanLiteral<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let value = self.value(ast).clone_in(ast);
            ast.boolean_literal(span, value)
        }
    }
    impl<'a, B> CloneIn<'a, B> for NullLiteral<B> {
        type Cloned = NullLiteral<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            ast.null_literal(span)
        }
    }
    impl<'a, B> CloneIn<'a, B> for RegExpLiteral<B> {
        type Cloned = RegExpLiteral<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let pattern = self.pattern(ast).clone_in(ast);
            let flags = self.flags(ast).clone_in(ast);
            ast.reg_exp_literal(span, pattern, flags)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TemplateLiteral<B> {
        type Cloned = TemplateLiteral<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let quasis = self.quasis(ast).clone_in(ast);
            let expressions = self.expressions(ast).clone_in(ast);
            ast.template_literal(span, quasis, expressions)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TemplateElement<B> {
        type Cloned = TemplateElement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let cooked = self.cooked(ast).clone_in(ast);
            let raw = self.raw(ast).clone_in(ast);
            let tail = self.tail(ast).clone_in(ast);
            let is_cooked_undefined = self.is_cooked_undefined(ast).clone_in(ast);
            ast.template_element(span, cooked, raw, tail, is_cooked_undefined)
        }
    }
    impl<'a, B> CloneIn<'a, B> for IdentifierReference<B> {
        type Cloned = IdentifierReference<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let name = self.name(ast).clone_in(ast);
            ast.identifier_reference(span, name)
        }
    }
    impl<'a, B> CloneIn<'a, B> for PrivateIdentifier<B> {
        type Cloned = PrivateIdentifier<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let name = self.name(ast).clone_in(ast);
            ast.private_identifier(span, name)
        }
    }
    impl<'a, B> CloneIn<'a, B> for BindingIdentifier<B> {
        type Cloned = BindingIdentifier<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let name = self.name(ast).clone_in(ast);
            ast.binding_identifier(span, name)
        }
    }
    impl<'a, B> CloneIn<'a, B> for IdentifierName<B> {
        type Cloned = IdentifierName<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let name = self.name(ast).clone_in(ast);
            ast.identifier_name(span, name)
        }
    }
    impl<'a, B> CloneIn<'a, B> for LabelIdentifier<B> {
        type Cloned = LabelIdentifier<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let name = self.name(ast).clone_in(ast);
            ast.label_identifier(span, name)
        }
    }
    impl<'a, B> CloneIn<'a, B> for AssignmentPattern<B> {
        type Cloned = AssignmentPattern<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let left = self.left(ast).clone_in(ast);
            let right = self.right(ast).clone_in(ast);
            ast.assignment_pattern(span, left, right)
        }
    }
    impl<'a, B> CloneIn<'a, B> for BindingRestElement<B> {
        type Cloned = BindingRestElement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let argument = self.argument(ast).clone_in(ast);
            ast.binding_rest_element(span, argument)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ArrayPattern<B> {
        type Cloned = ArrayPattern<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let elements = self.elements(ast).clone_in(ast);
            let rest = self.rest(ast).clone_in(ast);
            ast.array_pattern(span, elements, rest)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ObjectPattern<B> {
        type Cloned = ObjectPattern<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let properties = self.properties(ast).clone_in(ast);
            let rest = self.rest(ast).clone_in(ast);
            ast.object_pattern(span, properties, rest)
        }
    }
    impl<'a, B> CloneIn<'a, B> for BindingProperty<B> {
        type Cloned = BindingProperty<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let key = self.key(ast).clone_in(ast);
            let value = self.value(ast).clone_in(ast);
            let shorthand = self.shorthand(ast).clone_in(ast);
            let computed = self.computed(ast).clone_in(ast);
            ast.binding_property(span, key, value, shorthand, computed)
        }
    }
    impl<'a, B> CloneIn<'a, B> for BinaryExpression<B> {
        type Cloned = BinaryExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let left = self.left(ast).clone_in(ast);
            let right = self.right(ast).clone_in(ast);
            let operator = self.operator(ast).clone_in(ast);
            ast.binary_expression(span, left, right, operator)
        }
    }
    impl<'a, B> CloneIn<'a, B> for LogicalExpression<B> {
        type Cloned = LogicalExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let left = self.left(ast).clone_in(ast);
            let right = self.right(ast).clone_in(ast);
            let operator = self.operator(ast).clone_in(ast);
            ast.logical_expression(span, left, right, operator)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ConditionalExpression<B> {
        type Cloned = ConditionalExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let test = self.test(ast).clone_in(ast);
            let consequent = self.consequent(ast).clone_in(ast);
            let alternate = self.alternate(ast).clone_in(ast);
            ast.conditional_expression(span, test, consequent, alternate)
        }
    }
    impl<'a, B> CloneIn<'a, B> for UnaryExpression<B> {
        type Cloned = UnaryExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let argument = self.argument(ast).clone_in(ast);
            let operator = self.operator(ast).clone_in(ast);
            ast.unary_expression(span, argument, operator)
        }
    }
    impl<'a, B> CloneIn<'a, B> for UpdateExpression<B> {
        type Cloned = UpdateExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let argument = self.argument(ast).clone_in(ast);
            let operator = self.operator(ast).clone_in(ast);
            let prefix = self.prefix(ast).clone_in(ast);
            ast.update_expression(span, argument, operator, prefix)
        }
    }
    impl<'a, B> CloneIn<'a, B> for AssignmentExpression<B> {
        type Cloned = AssignmentExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let left = self.left(ast).clone_in(ast);
            let right = self.right(ast).clone_in(ast);
            let operator = self.operator(ast).clone_in(ast);
            ast.assignment_expression(span, left, right, operator)
        }
    }
    impl<'a, B> CloneIn<'a, B> for VariableDeclaration<B> {
        type Cloned = VariableDeclaration<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let kind = self.kind(ast).clone_in(ast);
            let declarators = self.declarators(ast).clone_in(ast);
            let declare = self.declare(ast).clone_in(ast);
            ast.variable_declaration(span, kind, declarators, declare)
        }
    }
    impl<'a, B> CloneIn<'a, B> for VariableDeclarator<B> {
        type Cloned = VariableDeclarator<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let id = self.id(ast).clone_in(ast);
            let type_annotation = self.type_annotation(ast).clone_in(ast);
            let init = self.init(ast).clone_in(ast);
            let definite = self.definite(ast).clone_in(ast);
            ast.variable_declarator(span, id, type_annotation, init, definite)
        }
    }
    impl<'a, B> CloneIn<'a, B> for IfStatement<B> {
        type Cloned = IfStatement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let test = self.test(ast).clone_in(ast);
            let consequent = self.consequent(ast).clone_in(ast);
            let alternate = self.alternate(ast).clone_in(ast);
            ast.if_statement(span, test, consequent, alternate)
        }
    }
    impl<'a, B> CloneIn<'a, B> for SwitchStatement<B> {
        type Cloned = SwitchStatement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let discriminant = self.discriminant(ast).clone_in(ast);
            let cases = self.cases(ast).clone_in(ast);
            ast.switch_statement(span, discriminant, cases)
        }
    }
    impl<'a, B> CloneIn<'a, B> for SwitchCase<B> {
        type Cloned = SwitchCase<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let test = self.test(ast).clone_in(ast);
            let consequent = self.consequent(ast).clone_in(ast);
            ast.switch_case(span, test, consequent)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ForStatement<B> {
        type Cloned = ForStatement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let init = self.init(ast).clone_in(ast);
            let test = self.test(ast).clone_in(ast);
            let update = self.update(ast).clone_in(ast);
            let body = self.body(ast).clone_in(ast);
            ast.for_statement(span, init, test, update, body)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ForInStatement<B> {
        type Cloned = ForInStatement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let left = self.left(ast).clone_in(ast);
            let right = self.right(ast).clone_in(ast);
            let body = self.body(ast).clone_in(ast);
            ast.for_in_statement(span, left, right, body)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ForOfStatement<B> {
        type Cloned = ForOfStatement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let left = self.left(ast).clone_in(ast);
            let right = self.right(ast).clone_in(ast);
            let body = self.body(ast).clone_in(ast);
            let r#await = self.r#await(ast).clone_in(ast);
            ast.for_of_statement(span, left, right, body, r#await)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TryStatement<B> {
        type Cloned = TryStatement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let block = self.block(ast).clone_in(ast);
            let handler = self.handler(ast).clone_in(ast);
            let finalizer = self.finalizer(ast).clone_in(ast);
            ast.try_statement(span, block, handler, finalizer)
        }
    }
    impl<'a, B> CloneIn<'a, B> for CatchClause<B> {
        type Cloned = CatchClause<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let param = self.param(ast).clone_in(ast);
            let type_annotation = self.type_annotation(ast).clone_in(ast);
            let body = self.body(ast).clone_in(ast);
            ast.catch_clause(span, param, type_annotation, body)
        }
    }
    impl<'a, B> CloneIn<'a, B> for BreakStatement<B> {
        type Cloned = BreakStatement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let label = self.label(ast).clone_in(ast);
            ast.break_statement(span, label)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ContinueStatement<B> {
        type Cloned = ContinueStatement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let label = self.label(ast).clone_in(ast);
            ast.continue_statement(span, label)
        }
    }
    impl<'a, B> CloneIn<'a, B> for LabeledStatement<B> {
        type Cloned = LabeledStatement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let label = self.label(ast).clone_in(ast);
            let body = self.body(ast).clone_in(ast);
            ast.labeled_statement(span, label, body)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ExpressionStatement<B> {
        type Cloned = ExpressionStatement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let expression = self.expression(ast).clone_in(ast);
            ast.expression_statement(span, expression)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ReturnStatement<B> {
        type Cloned = ReturnStatement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let argument = self.argument(ast).clone_in(ast);
            ast.return_statement(span, argument)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ThrowStatement<B> {
        type Cloned = ThrowStatement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let argument = self.argument(ast).clone_in(ast);
            ast.throw_statement(span, argument)
        }
    }
    impl<'a, B> CloneIn<'a, B> for DebuggerStatement<B> {
        type Cloned = DebuggerStatement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            ast.debugger_statement(span)
        }
    }
    impl<'a, B> CloneIn<'a, B> for EmptyStatement<B> {
        type Cloned = EmptyStatement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            ast.empty_statement(span)
        }
    }
    impl<'a, B> CloneIn<'a, B> for Directive<B> {
        type Cloned = Directive<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let expression = self.expression(ast).clone_in(ast);
            let value = self.value(ast).clone_in(ast);
            ast.directive(span, expression, value)
        }
    }
    impl<'a, B> CloneIn<'a, B> for Decorator<B> {
        type Cloned = Decorator<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let expression = self.expression(ast).clone_in(ast);
            ast.decorator(span, expression)
        }
    }
    impl<'a, B> CloneIn<'a, B> for Class<B> {
        type Cloned = Class<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let class_type = self.class_type(ast).clone_in(ast);
            let decorators = self.decorators(ast).clone_in(ast);
            let id = self.id(ast).clone_in(ast);
            let type_parameters = self.type_parameters(ast).clone_in(ast);
            let super_class = self.super_class(ast).clone_in(ast);
            let super_type_arguments = self.super_type_arguments(ast).clone_in(ast);
            let implements = self.implements(ast).clone_in(ast);
            let body = self.body(ast).clone_in(ast);
            let r#abstract = self.r#abstract(ast).clone_in(ast);
            let declare = self.declare(ast).clone_in(ast);
            ast.class(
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
            )
        }
    }
    impl<'a, B> CloneIn<'a, B> for ClassBody<B> {
        type Cloned = ClassBody<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let body = self.body(ast).clone_in(ast);
            ast.class_body(span, body)
        }
    }
    impl<'a, B> CloneIn<'a, B> for MethodDefinition<B> {
        type Cloned = MethodDefinition<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let decorators = self.decorators(ast).clone_in(ast);
            let key = self.key(ast).clone_in(ast);
            let value = self.value(ast).clone_in(ast);
            let kind = self.kind(ast).clone_in(ast);
            let computed = self.computed(ast).clone_in(ast);
            let r#static = self.r#static(ast).clone_in(ast);
            let r#override = self.r#override(ast).clone_in(ast);
            let optional = self.optional(ast).clone_in(ast);
            let r#abstract = self.r#abstract(ast).clone_in(ast);
            let accessibility = self.accessibility(ast).clone_in(ast);
            ast.method_definition(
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
            )
        }
    }
    impl<'a, B> CloneIn<'a, B> for PropertyDefinition<B> {
        type Cloned = PropertyDefinition<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let decorators = self.decorators(ast).clone_in(ast);
            let key = self.key(ast).clone_in(ast);
            let type_annotation = self.type_annotation(ast).clone_in(ast);
            let value = self.value(ast).clone_in(ast);
            let computed = self.computed(ast).clone_in(ast);
            let r#static = self.r#static(ast).clone_in(ast);
            let accessor = self.accessor(ast).clone_in(ast);
            let declare = self.declare(ast).clone_in(ast);
            let r#override = self.r#override(ast).clone_in(ast);
            let optional = self.optional(ast).clone_in(ast);
            let definite = self.definite(ast).clone_in(ast);
            let readonly = self.readonly(ast).clone_in(ast);
            let r#abstract = self.r#abstract(ast).clone_in(ast);
            let accessibility = self.accessibility(ast).clone_in(ast);
            ast.property_definition(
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
            )
        }
    }
    impl<'a, B> CloneIn<'a, B> for StaticBlock<B> {
        type Cloned = StaticBlock<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let body = self.body(ast).clone_in(ast);
            ast.static_block(span, body)
        }
    }
    impl<'a, B> CloneIn<'a, B> for Function<B> {
        type Cloned = Function<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let function_type = self.function_type(ast).clone_in(ast);
            let id = self.id(ast).clone_in(ast);
            let type_parameters = self.type_parameters(ast).clone_in(ast);
            let this_param = self.this_param(ast).clone_in(ast);
            let params = self.params(ast).clone_in(ast);
            let return_type = self.return_type(ast).clone_in(ast);
            let body = self.body(ast).clone_in(ast);
            let generator = self.generator(ast).clone_in(ast);
            let r#async = self.r#async(ast).clone_in(ast);
            let cloned = ast.function(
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
            );
            if self.no_side_effects(ast) {
                cloned.set_no_side_effects(ast, true);
            }
            cloned
        }
    }
    impl<'a, B> CloneIn<'a, B> for FunctionBody<B> {
        type Cloned = FunctionBody<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let directives = self.directives(ast).clone_in(ast);
            let body = self.body(ast).clone_in(ast);
            ast.function_body(span, directives, body)
        }
    }
    impl<'a, B> CloneIn<'a, B> for BlockStatement<B> {
        type Cloned = BlockStatement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let body = self.body(ast).clone_in(ast);
            ast.block_statement(span, body)
        }
    }
    impl<'a, B> CloneIn<'a, B> for WhileStatement<B> {
        type Cloned = WhileStatement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let test = self.test(ast).clone_in(ast);
            let body = self.body(ast).clone_in(ast);
            ast.while_statement(span, test, body)
        }
    }
    impl<'a, B> CloneIn<'a, B> for DoWhileStatement<B> {
        type Cloned = DoWhileStatement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let body = self.body(ast).clone_in(ast);
            let test = self.test(ast).clone_in(ast);
            ast.do_while_statement(span, body, test)
        }
    }
    impl<'a, B> CloneIn<'a, B> for WithStatement<B> {
        type Cloned = WithStatement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let object = self.object(ast).clone_in(ast);
            let body = self.body(ast).clone_in(ast);
            ast.with_statement(span, object, body)
        }
    }
    impl<'a, B> CloneIn<'a, B> for FormalParameters<B> {
        type Cloned = FormalParameters<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let items = self.items(ast).clone_in(ast);
            let rest = self.rest(ast).clone_in(ast);
            let kind = self.kind(ast).clone_in(ast);
            ast.formal_parameters(span, items, rest, kind)
        }
    }
    impl<'a, B> CloneIn<'a, B> for FormalParameter<B> {
        type Cloned = FormalParameter<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let decorators = self.decorators(ast).clone_in(ast);
            let pattern = self.pattern(ast).clone_in(ast);
            let type_annotation = self.type_annotation(ast).clone_in(ast);
            let initializer = self.initializer(ast).clone_in(ast);
            let optional = self.optional(ast).clone_in(ast);
            ast.formal_parameter(
                span,
                decorators,
                pattern,
                type_annotation,
                initializer,
                optional,
            )
        }
    }
    impl<'a, B> CloneIn<'a, B> for FormalParameterRest<B> {
        type Cloned = FormalParameterRest<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let decorators = self.decorators(ast).clone_in(ast);
            let argument = self.argument(ast).clone_in(ast);
            let type_annotation = self.type_annotation(ast).clone_in(ast);
            ast.formal_parameter_rest(span, decorators, argument, type_annotation)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ArrayExpression<B> {
        type Cloned = ArrayExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let elements = self.elements(ast).clone_in(ast);
            ast.array_expression(span, elements)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ObjectExpression<B> {
        type Cloned = ObjectExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let properties = self.properties(ast).clone_in(ast);
            ast.object_expression(span, properties)
        }
    }
    impl<'a, B> CloneIn<'a, B> for SpreadElement<B> {
        type Cloned = SpreadElement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let argument = self.argument(ast).clone_in(ast);
            ast.spread_element(span, argument)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ObjectProperty<B> {
        type Cloned = ObjectProperty<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let key = self.key(ast).clone_in(ast);
            let value = self.value(ast).clone_in(ast);
            let kind = self.kind(ast).clone_in(ast);
            let method = self.method(ast).clone_in(ast);
            let shorthand = self.shorthand(ast).clone_in(ast);
            let computed = self.computed(ast).clone_in(ast);
            ast.object_property(span, key, value, kind, method, shorthand, computed)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ParenthesizedExpression<B> {
        type Cloned = ParenthesizedExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let expression = self.expression(ast).clone_in(ast);
            ast.parenthesized_expression(span, expression)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ArrowFunctionExpression<B> {
        type Cloned = ArrowFunctionExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let expression = self.expression(ast).clone_in(ast);
            let r#async = self.r#async(ast).clone_in(ast);
            let type_parameters = self.type_parameters(ast).clone_in(ast);
            let params = self.params(ast).clone_in(ast);
            let return_type = self.return_type(ast).clone_in(ast);
            let body = self.body(ast).clone_in(ast);
            let cloned = ast.arrow_function_expression(
                span,
                expression,
                r#async,
                type_parameters,
                params,
                return_type,
                body,
            );
            if self.no_side_effects(ast) {
                cloned.set_no_side_effects(ast, true);
            }
            cloned
        }
    }
    impl<'a, B> CloneIn<'a, B> for SequenceExpression<B> {
        type Cloned = SequenceExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let expressions = self.expressions(ast).clone_in(ast);
            ast.sequence_expression(span, expressions)
        }
    }
    impl<'a, B> CloneIn<'a, B> for MemberExpression<B> {
        type Cloned = MemberExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let object = self.object(ast).clone_in(ast);
            let property = self.property(ast).clone_in(ast);
            let computed = self.computed(ast).clone_in(ast);
            let optional = self.optional(ast).clone_in(ast);
            ast.member_expression(span, object, property, computed, optional)
        }
    }
    impl<'a, B> CloneIn<'a, B> for CallExpression<B> {
        type Cloned = CallExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let callee = self.callee(ast).clone_in(ast);
            let type_arguments = self.type_arguments(ast).clone_in(ast);
            let arguments = self.arguments(ast).clone_in(ast);
            let optional = self.optional(ast).clone_in(ast);
            let cloned = ast.call_expression(span, callee, type_arguments, arguments, optional);
            if self.pure(ast) {
                cloned.set_pure(ast, true);
            }
            if self.noinline(ast) {
                cloned.set_noinline(ast, true);
            }
            cloned
        }
    }
    impl<'a, B> CloneIn<'a, B> for ChainExpression<B> {
        type Cloned = ChainExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let expression = self.expression(ast).clone_in(ast);
            ast.chain_expression(span, expression)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TaggedTemplateExpression<B> {
        type Cloned = TaggedTemplateExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let tag = self.tag(ast).clone_in(ast);
            let type_arguments = self.type_arguments(ast).clone_in(ast);
            let quasi = self.quasi(ast).clone_in(ast);
            let cloned = ast.tagged_template_expression(span, tag, type_arguments, quasi);
            if self.pure(ast) {
                cloned.set_pure(ast, true);
            }
            cloned
        }
    }
    impl<'a, B> CloneIn<'a, B> for NewExpression<B> {
        type Cloned = NewExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let callee = self.callee(ast).clone_in(ast);
            let type_arguments = self.type_arguments(ast).clone_in(ast);
            let arguments = self.arguments(ast).clone_in(ast);
            let cloned = ast.new_expression(span, callee, type_arguments, arguments);
            if self.pure(ast) {
                cloned.set_pure(ast, true);
            }
            cloned
        }
    }
    impl<'a, B> CloneIn<'a, B> for AwaitExpression<B> {
        type Cloned = AwaitExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let argument = self.argument(ast).clone_in(ast);
            ast.await_expression(span, argument)
        }
    }
    impl<'a, B> CloneIn<'a, B> for YieldExpression<B> {
        type Cloned = YieldExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let argument = self.argument(ast).clone_in(ast);
            let delegate = self.delegate(ast).clone_in(ast);
            ast.yield_expression(span, argument, delegate)
        }
    }
    impl<'a, B> CloneIn<'a, B> for MetaProperty<B> {
        type Cloned = MetaProperty<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let meta = self.meta(ast).clone_in(ast);
            let property = self.property(ast).clone_in(ast);
            ast.meta_property(span, meta, property)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ImportExpression<B> {
        type Cloned = ImportExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let source = self.source(ast).clone_in(ast);
            let options = self.options(ast).clone_in(ast);
            let phase = self.phase(ast).clone_in(ast);
            let sync = self.sync(ast).clone_in(ast);
            ast.import_expression(span, source, options, phase, sync)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ImportDeclaration<B> {
        type Cloned = ImportDeclaration<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let specifiers = self.specifiers(ast).clone_in(ast);
            let source = self.source(ast).clone_in(ast);
            let attributes = self.attributes(ast).clone_in(ast);
            let phase = self.phase(ast).clone_in(ast);
            let import_kind = self.import_kind(ast).clone_in(ast);
            ast.import_declaration(span, specifiers, source, attributes, phase, import_kind)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ImportSpecifier<B> {
        type Cloned = ImportSpecifier<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let imported = self.imported(ast).clone_in(ast);
            let local = self.local(ast).clone_in(ast);
            let import_kind = self.import_kind(ast).clone_in(ast);
            ast.import_specifier(span, imported, local, import_kind)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ImportDefaultSpecifier<B> {
        type Cloned = ImportDefaultSpecifier<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let local = self.local(ast).clone_in(ast);
            ast.import_default_specifier(span, local)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ImportNamespaceSpecifier<B> {
        type Cloned = ImportNamespaceSpecifier<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let local = self.local(ast).clone_in(ast);
            ast.import_namespace_specifier(span, local)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ImportAttribute<B> {
        type Cloned = ImportAttribute<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let key = self.key(ast).clone_in(ast);
            let value = self.value(ast).clone_in(ast);
            ast.import_attribute(span, key, value)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ExportNamedDeclaration<B> {
        type Cloned = ExportNamedDeclaration<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let declaration = self.declaration(ast).clone_in(ast);
            let specifiers = self.specifiers(ast).clone_in(ast);
            let source = self.source(ast).clone_in(ast);
            let attributes = self.attributes(ast).clone_in(ast);
            let export_kind = self.export_kind(ast).clone_in(ast);
            ast.export_named_declaration(
                span,
                declaration,
                specifiers,
                source,
                attributes,
                export_kind,
            )
        }
    }
    impl<'a, B> CloneIn<'a, B> for ExportDefaultDeclaration<B> {
        type Cloned = ExportDefaultDeclaration<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let declaration = self.declaration(ast).clone_in(ast);
            ast.export_default_declaration(span, declaration)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ExportAllDeclaration<B> {
        type Cloned = ExportAllDeclaration<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let exported = self.exported(ast).clone_in(ast);
            let source = self.source(ast).clone_in(ast);
            let attributes = self.attributes(ast).clone_in(ast);
            let export_kind = self.export_kind(ast).clone_in(ast);
            ast.export_all_declaration(span, exported, source, attributes, export_kind)
        }
    }
    impl<'a, B> CloneIn<'a, B> for ExportSpecifier<B> {
        type Cloned = ExportSpecifier<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let local = self.local(ast).clone_in(ast);
            let exported = self.exported(ast).clone_in(ast);
            let export_kind = self.export_kind(ast).clone_in(ast);
            ast.export_specifier(span, local, exported, export_kind)
        }
    }
    impl<'a, B> CloneIn<'a, B> for Hashbang<B> {
        type Cloned = Hashbang<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let value = self.value(ast).clone_in(ast);
            ast.hashbang(span, value)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsType<B> {
        type Cloned = TsType<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::TsAnyKeyword => Self::TsAnyKeyword(TsAnyKeyword(self.0).clone_in(ast)),
                NodeKind::TsUnknownKeyword => {
                    Self::TsUnknownKeyword(TsUnknownKeyword(self.0).clone_in(ast))
                }
                NodeKind::TsNeverKeyword => {
                    Self::TsNeverKeyword(TsNeverKeyword(self.0).clone_in(ast))
                }
                NodeKind::TsVoidKeyword => Self::TsVoidKeyword(TsVoidKeyword(self.0).clone_in(ast)),
                NodeKind::TsNullKeyword => Self::TsNullKeyword(TsNullKeyword(self.0).clone_in(ast)),
                NodeKind::TsUndefinedKeyword => {
                    Self::TsUndefinedKeyword(TsUndefinedKeyword(self.0).clone_in(ast))
                }
                NodeKind::TsStringKeyword => {
                    Self::TsStringKeyword(TsStringKeyword(self.0).clone_in(ast))
                }
                NodeKind::TsNumberKeyword => {
                    Self::TsNumberKeyword(TsNumberKeyword(self.0).clone_in(ast))
                }
                NodeKind::TsBigIntKeyword => {
                    Self::TsBigIntKeyword(TsBigIntKeyword(self.0).clone_in(ast))
                }
                NodeKind::TsBooleanKeyword => {
                    Self::TsBooleanKeyword(TsBooleanKeyword(self.0).clone_in(ast))
                }
                NodeKind::TsSymbolKeyword => {
                    Self::TsSymbolKeyword(TsSymbolKeyword(self.0).clone_in(ast))
                }
                NodeKind::TsObjectKeyword => {
                    Self::TsObjectKeyword(TsObjectKeyword(self.0).clone_in(ast))
                }
                NodeKind::TsIntrinsicKeyword => {
                    Self::TsIntrinsicKeyword(TsIntrinsicKeyword(self.0).clone_in(ast))
                }
                NodeKind::TsThisType => Self::TsThisType(TsThisType(self.0).clone_in(ast)),
                NodeKind::TsTypeReference => {
                    Self::TsTypeReference(TsTypeReference(self.0).clone_in(ast))
                }
                NodeKind::TsTypeQuery => Self::TsTypeQuery(TsTypeQuery(self.0).clone_in(ast)),
                NodeKind::TsImportType => Self::TsImportType(TsImportType(self.0).clone_in(ast)),
                NodeKind::TsLiteralType => Self::TsLiteralType(TsLiteralType(self.0).clone_in(ast)),
                NodeKind::TsTemplateLiteralType => {
                    Self::TsTemplateLiteralType(TsTemplateLiteralType(self.0).clone_in(ast))
                }
                NodeKind::TsArrayType => Self::TsArrayType(TsArrayType(self.0).clone_in(ast)),
                NodeKind::TsIndexedAccessType => {
                    Self::TsIndexedAccessType(TsIndexedAccessType(self.0).clone_in(ast))
                }
                NodeKind::TsTupleType => Self::TsTupleType(TsTupleType(self.0).clone_in(ast)),
                NodeKind::TsOptionalType => {
                    Self::TsOptionalType(TsOptionalType(self.0).clone_in(ast))
                }
                NodeKind::TsRestType => Self::TsRestType(TsRestType(self.0).clone_in(ast)),
                NodeKind::TsJsDocNullableType => {
                    Self::TsJsDocNullableType(TsJsDocNullableType(self.0).clone_in(ast))
                }
                NodeKind::TsJsDocNonNullableType => {
                    Self::TsJsDocNonNullableType(TsJsDocNonNullableType(self.0).clone_in(ast))
                }
                NodeKind::TsJsDocUnknownType => {
                    Self::TsJsDocUnknownType(TsJsDocUnknownType(self.0).clone_in(ast))
                }
                NodeKind::TsUnionType => Self::TsUnionType(TsUnionType(self.0).clone_in(ast)),
                NodeKind::TsIntersectionType => {
                    Self::TsIntersectionType(TsIntersectionType(self.0).clone_in(ast))
                }
                NodeKind::TsConditionalType => {
                    Self::TsConditionalType(TsConditionalType(self.0).clone_in(ast))
                }
                NodeKind::TsInferType => Self::TsInferType(TsInferType(self.0).clone_in(ast)),
                NodeKind::TsTypeOperator => {
                    Self::TsTypeOperator(TsTypeOperator(self.0).clone_in(ast))
                }
                NodeKind::TsParenthesizedType => {
                    Self::TsParenthesizedType(TsParenthesizedType(self.0).clone_in(ast))
                }
                NodeKind::TsFunctionType => {
                    Self::TsFunctionType(TsFunctionType(self.0).clone_in(ast))
                }
                NodeKind::TsConstructorType => {
                    Self::TsConstructorType(TsConstructorType(self.0).clone_in(ast))
                }
                NodeKind::TsTypePredicate => {
                    Self::TsTypePredicate(TsTypePredicate(self.0).clone_in(ast))
                }
                NodeKind::TsTypeLiteral => Self::TsTypeLiteral(TsTypeLiteral(self.0).clone_in(ast)),
                NodeKind::TsMappedType => Self::TsMappedType(TsMappedType(self.0).clone_in(ast)),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsTypeName<B> {
        type Cloned = TsTypeName<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierReference => {
                    Self::IdentifierReference(IdentifierReference(self.0).clone_in(ast))
                }
                NodeKind::TsQualifiedName => {
                    Self::TsQualifiedName(TsQualifiedName(self.0).clone_in(ast))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsQualifiedNameLeft<B> {
        type Cloned = TsQualifiedNameLeft<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierReference => {
                    Self::IdentifierReference(IdentifierReference(self.0).clone_in(ast))
                }
                NodeKind::IdentifierName => {
                    Self::IdentifierName(IdentifierName(self.0).clone_in(ast))
                }
                NodeKind::BindingIdentifier => {
                    Self::BindingIdentifier(BindingIdentifier(self.0).clone_in(ast))
                }
                NodeKind::ThisExpression => {
                    Self::ThisExpression(ThisExpression(self.0).clone_in(ast))
                }
                NodeKind::TsQualifiedName => {
                    Self::TsQualifiedName(TsQualifiedName(self.0).clone_in(ast))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsImportTypeQualifier<B> {
        type Cloned = TsImportTypeQualifier<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierName => {
                    Self::IdentifierName(IdentifierName(self.0).clone_in(ast))
                }
                NodeKind::TsQualifiedName => {
                    Self::TsQualifiedName(TsQualifiedName(self.0).clone_in(ast))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsTypeQueryExprName<B> {
        type Cloned = TsTypeQueryExprName<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierReference | NodeKind::TsQualifiedName => {
                    Self::TsTypeName(TsTypeName(self.0).clone_in(ast))
                }
                NodeKind::ThisExpression => {
                    Self::ThisExpression(ThisExpression(self.0).clone_in(ast))
                }
                NodeKind::TsImportType => Self::TsImportType(TsImportType(self.0).clone_in(ast)),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsLiteral<B> {
        type Cloned = TsLiteral<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::StringLiteral => Self::StringLiteral(StringLiteral(self.0).clone_in(ast)),
                NodeKind::NumericLiteral => {
                    Self::NumericLiteral(NumericLiteral(self.0).clone_in(ast))
                }
                NodeKind::BigIntLiteral => Self::BigIntLiteral(BigIntLiteral(self.0).clone_in(ast)),
                NodeKind::BooleanLiteral => {
                    Self::BooleanLiteral(BooleanLiteral(self.0).clone_in(ast))
                }
                NodeKind::TemplateLiteral => {
                    Self::TemplateLiteral(TemplateLiteral(self.0).clone_in(ast))
                }
                NodeKind::UnaryExpression => {
                    Self::UnaryExpression(UnaryExpression(self.0).clone_in(ast))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsTupleElement<B> {
        type Cloned = TsTupleElement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::TsAnyKeyword
                | NodeKind::TsUnknownKeyword
                | NodeKind::TsNeverKeyword
                | NodeKind::TsVoidKeyword
                | NodeKind::TsNullKeyword
                | NodeKind::TsUndefinedKeyword
                | NodeKind::TsStringKeyword
                | NodeKind::TsNumberKeyword
                | NodeKind::TsBigIntKeyword
                | NodeKind::TsBooleanKeyword
                | NodeKind::TsSymbolKeyword
                | NodeKind::TsObjectKeyword
                | NodeKind::TsIntrinsicKeyword
                | NodeKind::TsThisType
                | NodeKind::TsTypeReference
                | NodeKind::TsTypeQuery
                | NodeKind::TsImportType
                | NodeKind::TsLiteralType
                | NodeKind::TsTemplateLiteralType
                | NodeKind::TsArrayType
                | NodeKind::TsIndexedAccessType
                | NodeKind::TsTupleType
                | NodeKind::TsOptionalType
                | NodeKind::TsRestType
                | NodeKind::TsJsDocNullableType
                | NodeKind::TsJsDocNonNullableType
                | NodeKind::TsJsDocUnknownType
                | NodeKind::TsUnionType
                | NodeKind::TsIntersectionType
                | NodeKind::TsConditionalType
                | NodeKind::TsInferType
                | NodeKind::TsTypeOperator
                | NodeKind::TsParenthesizedType
                | NodeKind::TsFunctionType
                | NodeKind::TsConstructorType
                | NodeKind::TsTypePredicate
                | NodeKind::TsTypeLiteral
                | NodeKind::TsMappedType => Self::TsType(TsType(self.0).clone_in(ast)),
                NodeKind::TsNamedTupleMember => {
                    Self::TsNamedTupleMember(TsNamedTupleMember(self.0).clone_in(ast))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsTypeElement<B> {
        type Cloned = TsTypeElement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::TsPropertySignature => {
                    Self::TsPropertySignature(TsPropertySignature(self.0).clone_in(ast))
                }
                NodeKind::TsMethodSignature => {
                    Self::TsMethodSignature(TsMethodSignature(self.0).clone_in(ast))
                }
                NodeKind::TsCallSignatureDeclaration => Self::TsCallSignatureDeclaration(
                    TsCallSignatureDeclaration(self.0).clone_in(ast),
                ),
                NodeKind::TsConstructSignatureDeclaration => Self::TsConstructSignatureDeclaration(
                    TsConstructSignatureDeclaration(self.0).clone_in(ast),
                ),
                NodeKind::TsIndexSignature => {
                    Self::TsIndexSignature(TsIndexSignature(self.0).clone_in(ast))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsTypePredicateName<B> {
        type Cloned = TsTypePredicateName<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierName => {
                    Self::IdentifierName(IdentifierName(self.0).clone_in(ast))
                }
                NodeKind::TsThisType => Self::TsThisType(TsThisType(self.0).clone_in(ast)),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsEnumMemberName<B> {
        type Cloned = TsEnumMemberName<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierName => {
                    Self::IdentifierName(IdentifierName(self.0).clone_in(ast))
                }
                NodeKind::StringLiteral => Self::StringLiteral(StringLiteral(self.0).clone_in(ast)),
                NodeKind::TemplateLiteral => {
                    Self::TemplateLiteral(TemplateLiteral(self.0).clone_in(ast))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsModuleName<B> {
        type Cloned = TsModuleName<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::BindingIdentifier => {
                    Self::BindingIdentifier(BindingIdentifier(self.0).clone_in(ast))
                }
                NodeKind::StringLiteral => Self::StringLiteral(StringLiteral(self.0).clone_in(ast)),
                NodeKind::TsQualifiedName => {
                    Self::TsQualifiedName(TsQualifiedName(self.0).clone_in(ast))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsModuleBody<B> {
        type Cloned = TsModuleBody<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::TsModuleBlock => Self::TsModuleBlock(TsModuleBlock(self.0).clone_in(ast)),
                NodeKind::TsModuleDeclaration => {
                    Self::TsModuleDeclaration(TsModuleDeclaration(self.0).clone_in(ast))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsModuleReference<B> {
        type Cloned = TsModuleReference<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierReference | NodeKind::TsQualifiedName => {
                    Self::TsTypeName(TsTypeName(self.0).clone_in(ast))
                }
                NodeKind::TsExternalModuleReference => {
                    Self::TsExternalModuleReference(TsExternalModuleReference(self.0).clone_in(ast))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsFunction<B> {
        type Cloned = TsFunction<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let id = self.id(ast).clone_in(ast);
            let type_parameters = self.type_parameters(ast).clone_in(ast);
            let this_param = self.this_param(ast).clone_in(ast);
            let params = self.params(ast).clone_in(ast);
            let return_type = self.return_type(ast).clone_in(ast);
            let generator = self.generator(ast).clone_in(ast);
            let r#async = self.r#async(ast).clone_in(ast);
            let declare = self.declare(ast).clone_in(ast);
            ast.ts_function(
                span,
                id,
                type_parameters,
                this_param,
                params,
                return_type,
                generator,
                r#async,
                declare,
            )
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsMethodDefinition<B> {
        type Cloned = TsMethodDefinition<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let decorators = self.decorators(ast).clone_in(ast);
            let key = self.key(ast).clone_in(ast);
            let value = self.value(ast).clone_in(ast);
            let kind = self.kind(ast).clone_in(ast);
            let computed = self.computed(ast).clone_in(ast);
            let r#static = self.r#static(ast).clone_in(ast);
            let r#override = self.r#override(ast).clone_in(ast);
            let optional = self.optional(ast).clone_in(ast);
            let r#abstract = self.r#abstract(ast).clone_in(ast);
            let accessibility = self.accessibility(ast).clone_in(ast);
            ast.ts_method_definition(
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
            )
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsTypeAnnotation<B> {
        type Cloned = TsTypeAnnotation<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let type_annotation = self.type_annotation(ast).clone_in(ast);
            ast.ts_type_annotation(span, type_annotation)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsAnyKeyword<B> {
        type Cloned = TsAnyKeyword<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            ast.ts_any_keyword(span)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsUnknownKeyword<B> {
        type Cloned = TsUnknownKeyword<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            ast.ts_unknown_keyword(span)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsNeverKeyword<B> {
        type Cloned = TsNeverKeyword<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            ast.ts_never_keyword(span)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsVoidKeyword<B> {
        type Cloned = TsVoidKeyword<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            ast.ts_void_keyword(span)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsNullKeyword<B> {
        type Cloned = TsNullKeyword<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            ast.ts_null_keyword(span)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsUndefinedKeyword<B> {
        type Cloned = TsUndefinedKeyword<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            ast.ts_undefined_keyword(span)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsStringKeyword<B> {
        type Cloned = TsStringKeyword<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            ast.ts_string_keyword(span)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsNumberKeyword<B> {
        type Cloned = TsNumberKeyword<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            ast.ts_number_keyword(span)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsBigIntKeyword<B> {
        type Cloned = TsBigIntKeyword<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            ast.ts_big_int_keyword(span)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsBooleanKeyword<B> {
        type Cloned = TsBooleanKeyword<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            ast.ts_boolean_keyword(span)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsSymbolKeyword<B> {
        type Cloned = TsSymbolKeyword<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            ast.ts_symbol_keyword(span)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsObjectKeyword<B> {
        type Cloned = TsObjectKeyword<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            ast.ts_object_keyword(span)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsIntrinsicKeyword<B> {
        type Cloned = TsIntrinsicKeyword<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            ast.ts_intrinsic_keyword(span)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsThisType<B> {
        type Cloned = TsThisType<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            ast.ts_this_type(span)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsTypeReference<B> {
        type Cloned = TsTypeReference<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let type_name = self.type_name(ast).clone_in(ast);
            let type_arguments = self.type_arguments(ast).clone_in(ast);
            ast.ts_type_reference(span, type_name, type_arguments)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsQualifiedName<B> {
        type Cloned = TsQualifiedName<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let left = self.left(ast).clone_in(ast);
            let right = self.right(ast).clone_in(ast);
            ast.ts_qualified_name(span, left, right)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsTypeQuery<B> {
        type Cloned = TsTypeQuery<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let expr_name = self.expr_name(ast).clone_in(ast);
            let type_arguments = self.type_arguments(ast).clone_in(ast);
            ast.ts_type_query(span, expr_name, type_arguments)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsImportType<B> {
        type Cloned = TsImportType<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let source = self.source(ast).clone_in(ast);
            let options = self.options(ast).clone_in(ast);
            let qualifier = self.qualifier(ast).clone_in(ast);
            let type_arguments = self.type_arguments(ast).clone_in(ast);
            ast.ts_import_type(span, source, options, qualifier, type_arguments)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsTypeParameter<B> {
        type Cloned = TsTypeParameter<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let name = self.name(ast).clone_in(ast);
            let constraint = self.constraint(ast).clone_in(ast);
            let default = self.default(ast).clone_in(ast);
            let r#in = self.r#in(ast).clone_in(ast);
            let out = self.out(ast).clone_in(ast);
            let r#const = self.r#const(ast).clone_in(ast);
            ast.ts_type_parameter(span, name, constraint, default, r#in, out, r#const)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsTypeParameterDeclaration<B> {
        type Cloned = TsTypeParameterDeclaration<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let params = self.params(ast).clone_in(ast);
            ast.ts_type_parameter_declaration(span, params)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsTypeParameterInstantiation<B> {
        type Cloned = TsTypeParameterInstantiation<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let params = self.params(ast).clone_in(ast);
            ast.ts_type_parameter_instantiation(span, params)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsLiteralType<B> {
        type Cloned = TsLiteralType<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let literal = self.literal(ast).clone_in(ast);
            ast.ts_literal_type(span, literal)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsTemplateLiteralType<B> {
        type Cloned = TsTemplateLiteralType<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let quasis = self.quasis(ast).clone_in(ast);
            let types = self.types(ast).clone_in(ast);
            ast.ts_template_literal_type(span, quasis, types)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsArrayType<B> {
        type Cloned = TsArrayType<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let element_type = self.element_type(ast).clone_in(ast);
            ast.ts_array_type(span, element_type)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsIndexedAccessType<B> {
        type Cloned = TsIndexedAccessType<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let object_type = self.object_type(ast).clone_in(ast);
            let index_type = self.index_type(ast).clone_in(ast);
            ast.ts_indexed_access_type(span, object_type, index_type)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsTupleType<B> {
        type Cloned = TsTupleType<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let element_types = self.element_types(ast).clone_in(ast);
            ast.ts_tuple_type(span, element_types)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsNamedTupleMember<B> {
        type Cloned = TsNamedTupleMember<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let label = self.label(ast).clone_in(ast);
            let element_type = self.element_type(ast).clone_in(ast);
            let optional = self.optional(ast).clone_in(ast);
            ast.ts_named_tuple_member(span, label, element_type, optional)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsOptionalType<B> {
        type Cloned = TsOptionalType<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let type_annotation = self.type_annotation(ast).clone_in(ast);
            ast.ts_optional_type(span, type_annotation)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsRestType<B> {
        type Cloned = TsRestType<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let type_annotation = self.type_annotation(ast).clone_in(ast);
            ast.ts_rest_type(span, type_annotation)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsJsDocNullableType<B> {
        type Cloned = TsJsDocNullableType<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let type_annotation = self.type_annotation(ast).clone_in(ast);
            let postfix = self.postfix(ast).clone_in(ast);
            ast.ts_js_doc_nullable_type(span, type_annotation, postfix)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsJsDocNonNullableType<B> {
        type Cloned = TsJsDocNonNullableType<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let type_annotation = self.type_annotation(ast).clone_in(ast);
            let postfix = self.postfix(ast).clone_in(ast);
            ast.ts_js_doc_non_nullable_type(span, type_annotation, postfix)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsJsDocUnknownType<B> {
        type Cloned = TsJsDocUnknownType<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            ast.ts_js_doc_unknown_type(span)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsUnionType<B> {
        type Cloned = TsUnionType<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let types = self.types(ast).clone_in(ast);
            ast.ts_union_type(span, types)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsIntersectionType<B> {
        type Cloned = TsIntersectionType<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let types = self.types(ast).clone_in(ast);
            ast.ts_intersection_type(span, types)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsConditionalType<B> {
        type Cloned = TsConditionalType<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let check_type = self.check_type(ast).clone_in(ast);
            let extends_type = self.extends_type(ast).clone_in(ast);
            let true_type = self.true_type(ast).clone_in(ast);
            let false_type = self.false_type(ast).clone_in(ast);
            ast.ts_conditional_type(span, check_type, extends_type, true_type, false_type)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsInferType<B> {
        type Cloned = TsInferType<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let type_parameter = self.type_parameter(ast).clone_in(ast);
            ast.ts_infer_type(span, type_parameter)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsTypeOperator<B> {
        type Cloned = TsTypeOperator<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let operator = self.operator(ast).clone_in(ast);
            let type_annotation = self.type_annotation(ast).clone_in(ast);
            ast.ts_type_operator(span, operator, type_annotation)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsParenthesizedType<B> {
        type Cloned = TsParenthesizedType<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let type_annotation = self.type_annotation(ast).clone_in(ast);
            ast.ts_parenthesized_type(span, type_annotation)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsFunctionType<B> {
        type Cloned = TsFunctionType<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let type_parameters = self.type_parameters(ast).clone_in(ast);
            let this_param = self.this_param(ast).clone_in(ast);
            let params = self.params(ast).clone_in(ast);
            let return_type = self.return_type(ast).clone_in(ast);
            ast.ts_function_type(span, type_parameters, this_param, params, return_type)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsConstructorType<B> {
        type Cloned = TsConstructorType<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let type_parameters = self.type_parameters(ast).clone_in(ast);
            let params = self.params(ast).clone_in(ast);
            let return_type = self.return_type(ast).clone_in(ast);
            let r#abstract = self.r#abstract(ast).clone_in(ast);
            ast.ts_constructor_type(span, type_parameters, params, return_type, r#abstract)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsTypePredicate<B> {
        type Cloned = TsTypePredicate<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let parameter_name = self.parameter_name(ast).clone_in(ast);
            let type_annotation = self.type_annotation(ast).clone_in(ast);
            let asserts = self.asserts(ast).clone_in(ast);
            ast.ts_type_predicate(span, parameter_name, type_annotation, asserts)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsTypeLiteral<B> {
        type Cloned = TsTypeLiteral<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let members = self.members(ast).clone_in(ast);
            ast.ts_type_literal(span, members)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsMappedType<B> {
        type Cloned = TsMappedType<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let key = self.key(ast).clone_in(ast);
            let constraint = self.constraint(ast).clone_in(ast);
            let name_type = self.name_type(ast).clone_in(ast);
            let type_annotation = self.type_annotation(ast).clone_in(ast);
            let optional = self.optional(ast).clone_in(ast);
            let readonly = self.readonly(ast).clone_in(ast);
            ast.ts_mapped_type(
                span,
                key,
                constraint,
                name_type,
                type_annotation,
                optional,
                readonly,
            )
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsPropertySignature<B> {
        type Cloned = TsPropertySignature<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let key = self.key(ast).clone_in(ast);
            let type_annotation = self.type_annotation(ast).clone_in(ast);
            let computed = self.computed(ast).clone_in(ast);
            let optional = self.optional(ast).clone_in(ast);
            let readonly = self.readonly(ast).clone_in(ast);
            ast.ts_property_signature(span, key, type_annotation, computed, optional, readonly)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsMethodSignature<B> {
        type Cloned = TsMethodSignature<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let key = self.key(ast).clone_in(ast);
            let type_parameters = self.type_parameters(ast).clone_in(ast);
            let this_param = self.this_param(ast).clone_in(ast);
            let params = self.params(ast).clone_in(ast);
            let return_type = self.return_type(ast).clone_in(ast);
            let kind = self.kind(ast).clone_in(ast);
            let computed = self.computed(ast).clone_in(ast);
            let optional = self.optional(ast).clone_in(ast);
            ast.ts_method_signature(
                span,
                key,
                type_parameters,
                this_param,
                params,
                return_type,
                kind,
                computed,
                optional,
            )
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsCallSignatureDeclaration<B> {
        type Cloned = TsCallSignatureDeclaration<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let type_parameters = self.type_parameters(ast).clone_in(ast);
            let this_param = self.this_param(ast).clone_in(ast);
            let params = self.params(ast).clone_in(ast);
            let return_type = self.return_type(ast).clone_in(ast);
            ast.ts_call_signature_declaration(
                span,
                type_parameters,
                this_param,
                params,
                return_type,
            )
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsConstructSignatureDeclaration<B> {
        type Cloned = TsConstructSignatureDeclaration<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let type_parameters = self.type_parameters(ast).clone_in(ast);
            let params = self.params(ast).clone_in(ast);
            let return_type = self.return_type(ast).clone_in(ast);
            ast.ts_construct_signature_declaration(span, type_parameters, params, return_type)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsIndexSignature<B> {
        type Cloned = TsIndexSignature<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let parameters = self.parameters(ast).clone_in(ast);
            let type_annotation = self.type_annotation(ast).clone_in(ast);
            let readonly = self.readonly(ast).clone_in(ast);
            let r#static = self.r#static(ast).clone_in(ast);
            ast.ts_index_signature(span, parameters, type_annotation, readonly, r#static)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsTypeAliasDeclaration<B> {
        type Cloned = TsTypeAliasDeclaration<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let id = self.id(ast).clone_in(ast);
            let type_parameters = self.type_parameters(ast).clone_in(ast);
            let type_annotation = self.type_annotation(ast).clone_in(ast);
            let declare = self.declare(ast).clone_in(ast);
            ast.ts_type_alias_declaration(span, id, type_parameters, type_annotation, declare)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsInterfaceDeclaration<B> {
        type Cloned = TsInterfaceDeclaration<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let id = self.id(ast).clone_in(ast);
            let type_parameters = self.type_parameters(ast).clone_in(ast);
            let extends = self.extends(ast).clone_in(ast);
            let body = self.body(ast).clone_in(ast);
            let declare = self.declare(ast).clone_in(ast);
            ast.ts_interface_declaration(span, id, type_parameters, extends, body, declare)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsInterfaceBody<B> {
        type Cloned = TsInterfaceBody<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let body = self.body(ast).clone_in(ast);
            ast.ts_interface_body(span, body)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsInterfaceHeritage<B> {
        type Cloned = TsInterfaceHeritage<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let expression = self.expression(ast).clone_in(ast);
            let type_arguments = self.type_arguments(ast).clone_in(ast);
            ast.ts_interface_heritage(span, expression, type_arguments)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsClassImplements<B> {
        type Cloned = TsClassImplements<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let expression = self.expression(ast).clone_in(ast);
            let type_arguments = self.type_arguments(ast).clone_in(ast);
            ast.ts_class_implements(span, expression, type_arguments)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsEnumDeclaration<B> {
        type Cloned = TsEnumDeclaration<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let id = self.id(ast).clone_in(ast);
            let body = self.body(ast).clone_in(ast);
            let is_const = self.is_const(ast).clone_in(ast);
            let declare = self.declare(ast).clone_in(ast);
            ast.ts_enum_declaration(span, id, body, is_const, declare)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsEnumBody<B> {
        type Cloned = TsEnumBody<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let members = self.members(ast).clone_in(ast);
            ast.ts_enum_body(span, members)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsEnumMember<B> {
        type Cloned = TsEnumMember<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let id = self.id(ast).clone_in(ast);
            let initializer = self.initializer(ast).clone_in(ast);
            let computed = self.computed(ast).clone_in(ast);
            ast.ts_enum_member(span, id, initializer, computed)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsModuleDeclaration<B> {
        type Cloned = TsModuleDeclaration<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let id = self.id(ast).clone_in(ast);
            let attributes = self.attributes(ast).clone_in(ast);
            let body = self.body(ast).clone_in(ast);
            let kind = self.kind(ast).clone_in(ast);
            let declare = self.declare(ast).clone_in(ast);
            ast.ts_module_declaration(span, id, attributes, body, kind, declare)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsModuleBlock<B> {
        type Cloned = TsModuleBlock<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let directives = self.directives(ast).clone_in(ast);
            let body = self.body(ast).clone_in(ast);
            ast.ts_module_block(span, directives, body)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsGlobalDeclaration<B> {
        type Cloned = TsGlobalDeclaration<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let id = self.id(ast).clone_in(ast);
            let body = self.body(ast).clone_in(ast);
            let declare = self.declare(ast).clone_in(ast);
            ast.ts_global_declaration(span, id, body, declare)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsParameterProperty<B> {
        type Cloned = TsParameterProperty<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let decorators = self.decorators(ast).clone_in(ast);
            let parameter = self.parameter(ast).clone_in(ast);
            let r#override = self.r#override(ast).clone_in(ast);
            let readonly = self.readonly(ast).clone_in(ast);
            let accessibility = self.accessibility(ast).clone_in(ast);
            ast.ts_parameter_property(
                span,
                decorators,
                parameter,
                r#override,
                readonly,
                accessibility,
            )
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsThisParameter<B> {
        type Cloned = TsThisParameter<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let type_annotation = self.type_annotation(ast).clone_in(ast);
            ast.ts_this_parameter(span, type_annotation)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsAsExpression<B> {
        type Cloned = TsAsExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let expression = self.expression(ast).clone_in(ast);
            let type_annotation = self.type_annotation(ast).clone_in(ast);
            ast.ts_as_expression(span, expression, type_annotation)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsSatisfiesExpression<B> {
        type Cloned = TsSatisfiesExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let expression = self.expression(ast).clone_in(ast);
            let type_annotation = self.type_annotation(ast).clone_in(ast);
            ast.ts_satisfies_expression(span, expression, type_annotation)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsTypeAssertion<B> {
        type Cloned = TsTypeAssertion<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let type_annotation = self.type_annotation(ast).clone_in(ast);
            let expression = self.expression(ast).clone_in(ast);
            ast.ts_type_assertion(span, type_annotation, expression)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsNonNullExpression<B> {
        type Cloned = TsNonNullExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let expression = self.expression(ast).clone_in(ast);
            ast.ts_non_null_expression(span, expression)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsInstantiationExpression<B> {
        type Cloned = TsInstantiationExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let expression = self.expression(ast).clone_in(ast);
            let type_arguments = self.type_arguments(ast).clone_in(ast);
            ast.ts_instantiation_expression(span, expression, type_arguments)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsExportAssignment<B> {
        type Cloned = TsExportAssignment<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let expression = self.expression(ast).clone_in(ast);
            ast.ts_export_assignment(span, expression)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsNamespaceExportDeclaration<B> {
        type Cloned = TsNamespaceExportDeclaration<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let id = self.id(ast).clone_in(ast);
            ast.ts_namespace_export_declaration(span, id)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsImportEqualsDeclaration<B> {
        type Cloned = TsImportEqualsDeclaration<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let id = self.id(ast).clone_in(ast);
            let module_reference = self.module_reference(ast).clone_in(ast);
            let import_kind = self.import_kind(ast).clone_in(ast);
            ast.ts_import_equals_declaration(span, id, module_reference, import_kind)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsExternalModuleReference<B> {
        type Cloned = TsExternalModuleReference<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let expression = self.expression(ast).clone_in(ast);
            ast.ts_external_module_reference(span, expression)
        }
    }
    impl<'a, B> CloneIn<'a, B> for TsIndexSignatureParameter<B> {
        type Cloned = TsIndexSignatureParameter<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let name = self.name(ast).clone_in(ast);
            let type_annotation = self.type_annotation(ast).clone_in(ast);
            ast.ts_index_signature_parameter(span, name, type_annotation)
        }
    }
    impl<'a, B> CloneIn<'a, B> for JsxElementName<B> {
        type Cloned = JsxElementName<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::JsxIdentifier => Self::JsxIdentifier(JsxIdentifier(self.0).clone_in(ast)),
                NodeKind::JsxNamespacedName => {
                    Self::JsxNamespacedName(JsxNamespacedName(self.0).clone_in(ast))
                }
                NodeKind::JsxMemberExpression => {
                    Self::JsxMemberExpression(JsxMemberExpression(self.0).clone_in(ast))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for JsxMemberExpressionObject<B> {
        type Cloned = JsxMemberExpressionObject<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::JsxIdentifier => Self::JsxIdentifier(JsxIdentifier(self.0).clone_in(ast)),
                NodeKind::JsxMemberExpression => {
                    Self::JsxMemberExpression(JsxMemberExpression(self.0).clone_in(ast))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for JsxAttributeName<B> {
        type Cloned = JsxAttributeName<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::JsxIdentifier => Self::JsxIdentifier(JsxIdentifier(self.0).clone_in(ast)),
                NodeKind::JsxNamespacedName => {
                    Self::JsxNamespacedName(JsxNamespacedName(self.0).clone_in(ast))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for JsxAttributeItem<B> {
        type Cloned = JsxAttributeItem<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::JsxAttribute => Self::JsxAttribute(JsxAttribute(self.0).clone_in(ast)),
                NodeKind::JsxSpreadAttribute => {
                    Self::JsxSpreadAttribute(JsxSpreadAttribute(self.0).clone_in(ast))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for JsxAttributeValue<B> {
        type Cloned = JsxAttributeValue<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::StringLiteral => Self::StringLiteral(StringLiteral(self.0).clone_in(ast)),
                NodeKind::JsxExpressionContainer => {
                    Self::JsxExpressionContainer(JsxExpressionContainer(self.0).clone_in(ast))
                }
                NodeKind::JsxElement => Self::JsxElement(JsxElement(self.0).clone_in(ast)),
                NodeKind::JsxFragment => Self::JsxFragment(JsxFragment(self.0).clone_in(ast)),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for JsxExpression<B> {
        type Cloned = JsxExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierReference
                | NodeKind::ThisExpression
                | NodeKind::Super
                | NodeKind::MetaProperty
                | NodeKind::StringLiteral
                | NodeKind::NumericLiteral
                | NodeKind::BigIntLiteral
                | NodeKind::BooleanLiteral
                | NodeKind::NullLiteral
                | NodeKind::RegExpLiteral
                | NodeKind::TemplateLiteral
                | NodeKind::BinaryExpression
                | NodeKind::LogicalExpression
                | NodeKind::UnaryExpression
                | NodeKind::UpdateExpression
                | NodeKind::AssignmentExpression
                | NodeKind::ConditionalExpression
                | NodeKind::SequenceExpression
                | NodeKind::MemberExpression
                | NodeKind::CallExpression
                | NodeKind::ChainExpression
                | NodeKind::NewExpression
                | NodeKind::TaggedTemplateExpression
                | NodeKind::ArrowFunctionExpression
                | NodeKind::ArrayExpression
                | NodeKind::ObjectExpression
                | NodeKind::ParenthesizedExpression
                | NodeKind::Function
                | NodeKind::Class
                | NodeKind::ImportExpression
                | NodeKind::AwaitExpression
                | NodeKind::YieldExpression
                | NodeKind::PrivateIdentifier
                | NodeKind::TsAsExpression
                | NodeKind::TsSatisfiesExpression
                | NodeKind::TsTypeAssertion
                | NodeKind::TsNonNullExpression
                | NodeKind::TsInstantiationExpression
                | NodeKind::JsxElement
                | NodeKind::JsxFragment => Self::Expr(Expr(self.0).clone_in(ast)),
                NodeKind::JsxEmptyExpression => {
                    Self::JsxEmptyExpression(JsxEmptyExpression(self.0).clone_in(ast))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for JsxChild<B> {
        type Cloned = JsxChild<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let kind = unsafe { ast.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::JsxText => Self::JsxText(JsxText(self.0).clone_in(ast)),
                NodeKind::JsxExpressionContainer => {
                    Self::JsxExpressionContainer(JsxExpressionContainer(self.0).clone_in(ast))
                }
                NodeKind::JsxSpreadChild => {
                    Self::JsxSpreadChild(JsxSpreadChild(self.0).clone_in(ast))
                }
                NodeKind::JsxElement => Self::JsxElement(JsxElement(self.0).clone_in(ast)),
                NodeKind::JsxFragment => Self::JsxFragment(JsxFragment(self.0).clone_in(ast)),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, B> CloneIn<'a, B> for JsxElement<B> {
        type Cloned = JsxElement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let opening_element = self.opening_element(ast).clone_in(ast);
            let children = self.children(ast).clone_in(ast);
            let closing_element = self.closing_element(ast).clone_in(ast);
            ast.jsx_element(span, opening_element, children, closing_element)
        }
    }
    impl<'a, B> CloneIn<'a, B> for JsxOpeningElement<B> {
        type Cloned = JsxOpeningElement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let name = self.name(ast).clone_in(ast);
            let type_arguments = self.type_arguments(ast).clone_in(ast);
            let attributes = self.attributes(ast).clone_in(ast);
            let self_closing = self.self_closing(ast).clone_in(ast);
            ast.jsx_opening_element(span, name, type_arguments, attributes, self_closing)
        }
    }
    impl<'a, B> CloneIn<'a, B> for JsxClosingElement<B> {
        type Cloned = JsxClosingElement<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let name = self.name(ast).clone_in(ast);
            ast.jsx_closing_element(span, name)
        }
    }
    impl<'a, B> CloneIn<'a, B> for JsxFragment<B> {
        type Cloned = JsxFragment<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let opening_fragment = self.opening_fragment(ast).clone_in(ast);
            let children = self.children(ast).clone_in(ast);
            let closing_fragment = self.closing_fragment(ast).clone_in(ast);
            ast.jsx_fragment(span, opening_fragment, children, closing_fragment)
        }
    }
    impl<'a, B> CloneIn<'a, B> for JsxOpeningFragment<B> {
        type Cloned = JsxOpeningFragment<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            ast.jsx_opening_fragment(span)
        }
    }
    impl<'a, B> CloneIn<'a, B> for JsxClosingFragment<B> {
        type Cloned = JsxClosingFragment<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            ast.jsx_closing_fragment(span)
        }
    }
    impl<'a, B> CloneIn<'a, B> for JsxIdentifier<B> {
        type Cloned = JsxIdentifier<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let name = self.name(ast).clone_in(ast);
            ast.jsx_identifier(span, name)
        }
    }
    impl<'a, B> CloneIn<'a, B> for JsxNamespacedName<B> {
        type Cloned = JsxNamespacedName<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let namespace = self.namespace(ast).clone_in(ast);
            let name = self.name(ast).clone_in(ast);
            ast.jsx_namespaced_name(span, namespace, name)
        }
    }
    impl<'a, B> CloneIn<'a, B> for JsxMemberExpression<B> {
        type Cloned = JsxMemberExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let object = self.object(ast).clone_in(ast);
            let property = self.property(ast).clone_in(ast);
            ast.jsx_member_expression(span, object, property)
        }
    }
    impl<'a, B> CloneIn<'a, B> for JsxAttribute<B> {
        type Cloned = JsxAttribute<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let name = self.name(ast).clone_in(ast);
            let value = self.value(ast).clone_in(ast);
            ast.jsx_attribute(span, name, value)
        }
    }
    impl<'a, B> CloneIn<'a, B> for JsxSpreadAttribute<B> {
        type Cloned = JsxSpreadAttribute<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let argument = self.argument(ast).clone_in(ast);
            ast.jsx_spread_attribute(span, argument)
        }
    }
    impl<'a, B> CloneIn<'a, B> for JsxExpressionContainer<B> {
        type Cloned = JsxExpressionContainer<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let expression = self.expression(ast).clone_in(ast);
            ast.jsx_expression_container(span, expression)
        }
    }
    impl<'a, B> CloneIn<'a, B> for JsxEmptyExpression<B> {
        type Cloned = JsxEmptyExpression<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            ast.jsx_empty_expression(span)
        }
    }
    impl<'a, B> CloneIn<'a, B> for JsxText<B> {
        type Cloned = JsxText<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let value = self.value(ast).clone_in(ast);
            ast.jsx_text(span, value)
        }
    }
    impl<'a, B> CloneIn<'a, B> for JsxSpreadChild<B> {
        type Cloned = JsxSpreadChild<B>;
        #[inline]
        fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
            let span = self.span(ast).clone_in(ast);
            let expression = self.expression(ast).clone_in(ast);
            ast.jsx_spread_child(span, expression)
        }
    }
}
