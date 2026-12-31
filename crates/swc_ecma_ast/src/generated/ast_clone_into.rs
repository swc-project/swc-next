#![allow(unused, clippy::manual_map)]
#[cfg(not(all(target_arch = "wasm32", feature = "wasm_plugin")))]
mod native_impl {
    use crate::{Ast, CloneInto, ast::*};
    macro_rules! impl_clone_into_nodes {
        ($($name:ident),* $(,)?) => {
            $(impl < 'a, 'b, SrcB, DstB > CloneInto < 'a, 'b, SrcB, DstB > for $name <
            SrcB > { type Cloned = $name < DstB >; #[inline] fn clone_into_ast(& self,
            src : & Ast < 'a, SrcB >, dst : & mut Ast < 'b, DstB >,) -> Self::Cloned {
            $name (dst.clone_node_from(src, self.0)) } })*
        };
    }
    impl_clone_into_nodes!(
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
    use crate::{Ast, CloneInto, GetSpan, NodeKind, ast::*, handle::*};
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for Program<SrcB> {
        type Cloned = Program<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let directives = self.directives(src).clone_into_ast(src, dst);
            let body = self.body(src).clone_into_ast(src, dst);
            let hashbang = self.hashbang(src).clone_into_ast(src, dst);
            dst.program(span, directives, body, hashbang)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for Stmt<SrcB> {
        type Cloned = Stmt<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::BlockStatement => {
                    Stmt::BlockStatement(BlockStatement(self.0).clone_into_ast(src, dst))
                }
                NodeKind::BreakStatement => {
                    Stmt::BreakStatement(BreakStatement(self.0).clone_into_ast(src, dst))
                }
                NodeKind::ContinueStatement => {
                    Stmt::ContinueStatement(ContinueStatement(self.0).clone_into_ast(src, dst))
                }
                NodeKind::DebuggerStatement => {
                    Stmt::DebuggerStatement(DebuggerStatement(self.0).clone_into_ast(src, dst))
                }
                NodeKind::DoWhileStatement => {
                    Stmt::DoWhileStatement(DoWhileStatement(self.0).clone_into_ast(src, dst))
                }
                NodeKind::EmptyStatement => {
                    Stmt::EmptyStatement(EmptyStatement(self.0).clone_into_ast(src, dst))
                }
                NodeKind::ExpressionStatement => {
                    Stmt::ExpressionStatement(ExpressionStatement(self.0).clone_into_ast(src, dst))
                }
                NodeKind::ForInStatement => {
                    Stmt::ForInStatement(ForInStatement(self.0).clone_into_ast(src, dst))
                }
                NodeKind::ForOfStatement => {
                    Stmt::ForOfStatement(ForOfStatement(self.0).clone_into_ast(src, dst))
                }
                NodeKind::ForStatement => {
                    Stmt::ForStatement(ForStatement(self.0).clone_into_ast(src, dst))
                }
                NodeKind::IfStatement => {
                    Stmt::IfStatement(IfStatement(self.0).clone_into_ast(src, dst))
                }
                NodeKind::LabeledStatement => {
                    Stmt::LabeledStatement(LabeledStatement(self.0).clone_into_ast(src, dst))
                }
                NodeKind::ReturnStatement => {
                    Stmt::ReturnStatement(ReturnStatement(self.0).clone_into_ast(src, dst))
                }
                NodeKind::SwitchStatement => {
                    Stmt::SwitchStatement(SwitchStatement(self.0).clone_into_ast(src, dst))
                }
                NodeKind::ThrowStatement => {
                    Stmt::ThrowStatement(ThrowStatement(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TryStatement => {
                    Stmt::TryStatement(TryStatement(self.0).clone_into_ast(src, dst))
                }
                NodeKind::WhileStatement => {
                    Stmt::WhileStatement(WhileStatement(self.0).clone_into_ast(src, dst))
                }
                NodeKind::WithStatement => {
                    Stmt::WithStatement(WithStatement(self.0).clone_into_ast(src, dst))
                }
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
                    Stmt::Declaration(Decl(self.0).clone_into_ast(src, dst))
                }
                NodeKind::ImportDeclaration => {
                    Stmt::ImportDeclaration(ImportDeclaration(self.0).clone_into_ast(src, dst))
                }
                NodeKind::ExportNamedDeclaration => Stmt::ExportNamedDeclaration(
                    ExportNamedDeclaration(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::ExportDefaultDeclaration => Stmt::ExportDefaultDeclaration(
                    ExportDefaultDeclaration(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::ExportAllDeclaration => Stmt::ExportAllDeclaration(
                    ExportAllDeclaration(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsExportAssignment => {
                    Stmt::TsExportAssignment(TsExportAssignment(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsNamespaceExportDeclaration => Stmt::TsNamespaceExportDeclaration(
                    TsNamespaceExportDeclaration(self.0).clone_into_ast(src, dst),
                ),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for Decl<SrcB> {
        type Cloned = Decl<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::VariableDeclaration => {
                    Decl::VariableDeclaration(VariableDeclaration(self.0).clone_into_ast(src, dst))
                }
                NodeKind::Function => Decl::Function(Function(self.0).clone_into_ast(src, dst)),
                NodeKind::Class => Decl::Class(Class(self.0).clone_into_ast(src, dst)),
                NodeKind::TsFunction => {
                    Decl::TsFunction(TsFunction(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsTypeAliasDeclaration => Decl::TsTypeAliasDeclaration(
                    TsTypeAliasDeclaration(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsInterfaceDeclaration => Decl::TsInterfaceDeclaration(
                    TsInterfaceDeclaration(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsEnumDeclaration => {
                    Decl::TsEnumDeclaration(TsEnumDeclaration(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsModuleDeclaration => {
                    Decl::TsModuleDeclaration(TsModuleDeclaration(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsGlobalDeclaration => {
                    Decl::TsGlobalDeclaration(TsGlobalDeclaration(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsImportEqualsDeclaration => Decl::TsImportEqualsDeclaration(
                    TsImportEqualsDeclaration(self.0).clone_into_ast(src, dst),
                ),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for Expr<SrcB> {
        type Cloned = Expr<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierReference => {
                    Expr::IdentifierReference(IdentifierReference(self.0).clone_into_ast(src, dst))
                }
                NodeKind::ThisExpression => {
                    Expr::ThisExpression(ThisExpression(self.0).clone_into_ast(src, dst))
                }
                NodeKind::Super => Expr::Super(Super(self.0).clone_into_ast(src, dst)),
                NodeKind::MetaProperty => {
                    Expr::MetaProperty(MetaProperty(self.0).clone_into_ast(src, dst))
                }
                NodeKind::StringLiteral => {
                    Expr::StringLiteral(StringLiteral(self.0).clone_into_ast(src, dst))
                }
                NodeKind::NumericLiteral => {
                    Expr::NumericLiteral(NumericLiteral(self.0).clone_into_ast(src, dst))
                }
                NodeKind::BigIntLiteral => {
                    Expr::BigIntLiteral(BigIntLiteral(self.0).clone_into_ast(src, dst))
                }
                NodeKind::BooleanLiteral => {
                    Expr::BooleanLiteral(BooleanLiteral(self.0).clone_into_ast(src, dst))
                }
                NodeKind::NullLiteral => {
                    Expr::NullLiteral(NullLiteral(self.0).clone_into_ast(src, dst))
                }
                NodeKind::RegExpLiteral => {
                    Expr::RegExpLiteral(RegExpLiteral(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TemplateLiteral => {
                    Expr::TemplateLiteral(TemplateLiteral(self.0).clone_into_ast(src, dst))
                }
                NodeKind::BinaryExpression => {
                    Expr::BinaryExpression(BinaryExpression(self.0).clone_into_ast(src, dst))
                }
                NodeKind::LogicalExpression => {
                    Expr::LogicalExpression(LogicalExpression(self.0).clone_into_ast(src, dst))
                }
                NodeKind::UnaryExpression => {
                    Expr::UnaryExpression(UnaryExpression(self.0).clone_into_ast(src, dst))
                }
                NodeKind::UpdateExpression => {
                    Expr::UpdateExpression(UpdateExpression(self.0).clone_into_ast(src, dst))
                }
                NodeKind::AssignmentExpression => Expr::AssignmentExpression(
                    AssignmentExpression(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::ConditionalExpression => Expr::ConditionalExpression(
                    ConditionalExpression(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::SequenceExpression => {
                    Expr::SequenceExpression(SequenceExpression(self.0).clone_into_ast(src, dst))
                }
                NodeKind::MemberExpression => {
                    Expr::MemberExpression(MemberExpression(self.0).clone_into_ast(src, dst))
                }
                NodeKind::CallExpression => {
                    Expr::CallExpression(CallExpression(self.0).clone_into_ast(src, dst))
                }
                NodeKind::ChainExpression => {
                    Expr::ChainExpression(ChainExpression(self.0).clone_into_ast(src, dst))
                }
                NodeKind::NewExpression => {
                    Expr::NewExpression(NewExpression(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TaggedTemplateExpression => Expr::TaggedTemplateExpression(
                    TaggedTemplateExpression(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::ArrowFunctionExpression => Expr::ArrowFunctionExpression(
                    ArrowFunctionExpression(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::ArrayExpression => {
                    Expr::ArrayExpression(ArrayExpression(self.0).clone_into_ast(src, dst))
                }
                NodeKind::ObjectExpression => {
                    Expr::ObjectExpression(ObjectExpression(self.0).clone_into_ast(src, dst))
                }
                NodeKind::ParenthesizedExpression => Expr::ParenthesizedExpression(
                    ParenthesizedExpression(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::Function => Expr::Function(Function(self.0).clone_into_ast(src, dst)),
                NodeKind::Class => Expr::Class(Class(self.0).clone_into_ast(src, dst)),
                NodeKind::ImportExpression => {
                    Expr::ImportExpression(ImportExpression(self.0).clone_into_ast(src, dst))
                }
                NodeKind::AwaitExpression => {
                    Expr::AwaitExpression(AwaitExpression(self.0).clone_into_ast(src, dst))
                }
                NodeKind::YieldExpression => {
                    Expr::YieldExpression(YieldExpression(self.0).clone_into_ast(src, dst))
                }
                NodeKind::PrivateIdentifier => {
                    Expr::PrivateIdentifier(PrivateIdentifier(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsAsExpression => {
                    Expr::TsAsExpression(TsAsExpression(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsSatisfiesExpression => Expr::TsSatisfiesExpression(
                    TsSatisfiesExpression(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsTypeAssertion => {
                    Expr::TsTypeAssertion(TsTypeAssertion(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsNonNullExpression => {
                    Expr::TsNonNullExpression(TsNonNullExpression(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsInstantiationExpression => Expr::TsInstantiationExpression(
                    TsInstantiationExpression(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::JsxElement => {
                    Expr::JsxElement(JsxElement(self.0).clone_into_ast(src, dst))
                }
                NodeKind::JsxFragment => {
                    Expr::JsxFragment(JsxFragment(self.0).clone_into_ast(src, dst))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for BindingPattern<SrcB> {
        type Cloned = BindingPattern<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::BindingIdentifier => BindingPattern::BindingIdentifier(
                    BindingIdentifier(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::IdentifierReference
                | NodeKind::MemberExpression
                | NodeKind::TsAsExpression
                | NodeKind::TsSatisfiesExpression
                | NodeKind::TsTypeAssertion
                | NodeKind::TsNonNullExpression => BindingPattern::SimpleAssignmentTarget(
                    SimpleAssignmentTarget(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::AssignmentPattern => BindingPattern::AssignmentPattern(
                    AssignmentPattern(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::BindingRestElement => BindingPattern::BindingRestElement(
                    BindingRestElement(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::ArrayPattern => {
                    BindingPattern::ArrayPattern(ArrayPattern(self.0).clone_into_ast(src, dst))
                }
                NodeKind::ObjectPattern => {
                    BindingPattern::ObjectPattern(ObjectPattern(self.0).clone_into_ast(src, dst))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for AssignmentTarget<SrcB> {
        type Cloned = AssignmentTarget<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierReference
                | NodeKind::MemberExpression
                | NodeKind::TsAsExpression
                | NodeKind::TsSatisfiesExpression
                | NodeKind::TsTypeAssertion
                | NodeKind::TsNonNullExpression => AssignmentTarget::SimpleAssignmentTarget(
                    SimpleAssignmentTarget(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::ArrayPattern => AssignmentTarget::ArrayAssignmentTarget(
                    ArrayPattern(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::ObjectPattern => AssignmentTarget::ObjectAssignmentTarget(
                    ObjectPattern(self.0).clone_into_ast(src, dst),
                ),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for SimpleAssignmentTarget<SrcB> {
        type Cloned = SimpleAssignmentTarget<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierReference => SimpleAssignmentTarget::IdentifierReference(
                    IdentifierReference(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::MemberExpression => SimpleAssignmentTarget::MemberExpression(
                    MemberExpression(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsAsExpression => SimpleAssignmentTarget::TsAsExpression(
                    TsAsExpression(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsSatisfiesExpression => SimpleAssignmentTarget::TsSatisfiesExpression(
                    TsSatisfiesExpression(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsTypeAssertion => SimpleAssignmentTarget::TsTypeAssertion(
                    TsTypeAssertion(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsNonNullExpression => SimpleAssignmentTarget::TsNonNullExpression(
                    TsNonNullExpression(self.0).clone_into_ast(src, dst),
                ),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for PropertyKey<SrcB> {
        type Cloned = PropertyKey<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierName => {
                    PropertyKey::IdentifierName(IdentifierName(self.0).clone_into_ast(src, dst))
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
                | NodeKind::JsxFragment => PropertyKey::Expr(Expr(self.0).clone_into_ast(src, dst)),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ModuleExportName<SrcB> {
        type Cloned = ModuleExportName<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierName => ModuleExportName::IdentifierName(
                    IdentifierName(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::StringLiteral => {
                    ModuleExportName::StringLiteral(StringLiteral(self.0).clone_into_ast(src, dst))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for Argument<SrcB> {
        type Cloned = Argument<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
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
                | NodeKind::JsxFragment => Argument::Expr(Expr(self.0).clone_into_ast(src, dst)),
                NodeKind::SpreadElement => {
                    Argument::SpreadElement(SpreadElement(self.0).clone_into_ast(src, dst))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ObjectPropertyKind<SrcB> {
        type Cloned = ObjectPropertyKind<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::ObjectProperty => ObjectPropertyKind::ObjectProperty(
                    ObjectProperty(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::SpreadElement => ObjectPropertyKind::SpreadElement(
                    SpreadElement(self.0).clone_into_ast(src, dst),
                ),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ForStatementInit<SrcB> {
        type Cloned = ForStatementInit<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::VariableDeclaration => ForStatementInit::VariableDeclaration(
                    VariableDeclaration(self.0).clone_into_ast(src, dst),
                ),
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
                | NodeKind::JsxFragment => {
                    ForStatementInit::Expr(Expr(self.0).clone_into_ast(src, dst))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ForStatementLeft<SrcB> {
        type Cloned = ForStatementLeft<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::VariableDeclaration => ForStatementLeft::VariableDeclaration(
                    VariableDeclaration(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::IdentifierReference
                | NodeKind::MemberExpression
                | NodeKind::TsAsExpression
                | NodeKind::TsSatisfiesExpression
                | NodeKind::TsTypeAssertion
                | NodeKind::TsNonNullExpression
                | NodeKind::ArrayPattern
                | NodeKind::ObjectPattern => ForStatementLeft::AssignmentTarget(
                    AssignmentTarget(self.0).clone_into_ast(src, dst),
                ),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ArrowFunctionBody<SrcB> {
        type Cloned = ArrowFunctionBody<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::FunctionBody => {
                    ArrowFunctionBody::FunctionBody(FunctionBody(self.0).clone_into_ast(src, dst))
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
                | NodeKind::JsxFragment => {
                    ArrowFunctionBody::Expr(Expr(self.0).clone_into_ast(src, dst))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for FormalParameterItem<SrcB> {
        type Cloned = FormalParameterItem<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::FormalParameter => FormalParameterItem::FormalParameter(
                    FormalParameter(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsParameterProperty => FormalParameterItem::TsParameterProperty(
                    TsParameterProperty(self.0).clone_into_ast(src, dst),
                ),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for FormalParameterPattern<SrcB> {
        type Cloned = FormalParameterPattern<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::BindingIdentifier => FormalParameterPattern::BindingIdentifier(
                    BindingIdentifier(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::ArrayPattern => FormalParameterPattern::ArrayPattern(
                    ArrayPattern(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::ObjectPattern => FormalParameterPattern::ObjectPattern(
                    ObjectPattern(self.0).clone_into_ast(src, dst),
                ),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ClassElement<SrcB> {
        type Cloned = ClassElement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::MethodDefinition => ClassElement::MethodDefinition(
                    MethodDefinition(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::PropertyDefinition => ClassElement::PropertyDefinition(
                    PropertyDefinition(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::StaticBlock => {
                    ClassElement::StaticBlock(StaticBlock(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsMethodDefinition => ClassElement::TsMethodDefinition(
                    TsMethodDefinition(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsIndexSignature => ClassElement::TsIndexSignature(
                    TsIndexSignature(self.0).clone_into_ast(src, dst),
                ),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ImportDeclarationSpecifier<SrcB> {
        type Cloned = ImportDeclarationSpecifier<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::ImportSpecifier => ImportDeclarationSpecifier::ImportSpecifier(
                    ImportSpecifier(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::ImportDefaultSpecifier => {
                    ImportDeclarationSpecifier::ImportDefaultSpecifier(
                        ImportDefaultSpecifier(self.0).clone_into_ast(src, dst),
                    )
                }
                NodeKind::ImportNamespaceSpecifier => {
                    ImportDeclarationSpecifier::ImportNamespaceSpecifier(
                        ImportNamespaceSpecifier(self.0).clone_into_ast(src, dst),
                    )
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ExportDefaultDeclarationKind<SrcB> {
        type Cloned = ExportDefaultDeclarationKind<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::Function => {
                    let concrete = Function(self.0);
                    if concrete.function_type(src) == FunctionType::FunctionDeclaration {
                        ExportDefaultDeclarationKind::Function(concrete.clone_into_ast(src, dst))
                    } else {
                        ExportDefaultDeclarationKind::Expr(Expr(self.0).clone_into_ast(src, dst))
                    }
                }
                NodeKind::Class => {
                    let concrete = Class(self.0);
                    if concrete.class_type(src) == ClassType::ClassDeclaration {
                        ExportDefaultDeclarationKind::Class(concrete.clone_into_ast(src, dst))
                    } else {
                        ExportDefaultDeclarationKind::Expr(Expr(self.0).clone_into_ast(src, dst))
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
                | NodeKind::JsxFragment => {
                    ExportDefaultDeclarationKind::Expr(Expr(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsFunction => ExportDefaultDeclarationKind::TsFunction(
                    TsFunction(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsInterfaceDeclaration => {
                    ExportDefaultDeclarationKind::TsInterfaceDeclaration(
                        TsInterfaceDeclaration(self.0).clone_into_ast(src, dst),
                    )
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for Super<SrcB> {
        type Cloned = Super<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            dst.super_(span)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ThisExpression<SrcB> {
        type Cloned = ThisExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            dst.this_expression(span)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for StringLiteral<SrcB> {
        type Cloned = StringLiteral<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let value = self.value(src).clone_into_ast(src, dst);
            let raw = self.raw(src).clone_into_ast(src, dst);
            dst.string_literal(span, value, raw)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for NumericLiteral<SrcB> {
        type Cloned = NumericLiteral<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let value = self.value(src).clone_into_ast(src, dst);
            let raw = self.raw(src).clone_into_ast(src, dst);
            dst.numeric_literal(span, value, raw)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for BigIntLiteral<SrcB> {
        type Cloned = BigIntLiteral<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let raw = self.raw(src).clone_into_ast(src, dst);
            dst.big_int_literal(span, raw)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for BooleanLiteral<SrcB> {
        type Cloned = BooleanLiteral<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let value = self.value(src).clone_into_ast(src, dst);
            dst.boolean_literal(span, value)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for NullLiteral<SrcB> {
        type Cloned = NullLiteral<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            dst.null_literal(span)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for RegExpLiteral<SrcB> {
        type Cloned = RegExpLiteral<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let pattern = self.pattern(src).clone_into_ast(src, dst);
            let flags = self.flags(src).clone_into_ast(src, dst);
            dst.reg_exp_literal(span, pattern, flags)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TemplateLiteral<SrcB> {
        type Cloned = TemplateLiteral<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let quasis = self.quasis(src).clone_into_ast(src, dst);
            let expressions = self.expressions(src).clone_into_ast(src, dst);
            dst.template_literal(span, quasis, expressions)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TemplateElement<SrcB> {
        type Cloned = TemplateElement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let cooked = self.cooked(src).clone_into_ast(src, dst);
            let raw = self.raw(src).clone_into_ast(src, dst);
            let tail = self.tail(src).clone_into_ast(src, dst);
            let is_cooked_undefined = self.is_cooked_undefined(src).clone_into_ast(src, dst);
            dst.template_element(span, cooked, raw, tail, is_cooked_undefined)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for IdentifierReference<SrcB> {
        type Cloned = IdentifierReference<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let name = self.name(src).clone_into_ast(src, dst);
            dst.identifier_reference(span, name)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for PrivateIdentifier<SrcB> {
        type Cloned = PrivateIdentifier<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let name = self.name(src).clone_into_ast(src, dst);
            dst.private_identifier(span, name)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for BindingIdentifier<SrcB> {
        type Cloned = BindingIdentifier<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let name = self.name(src).clone_into_ast(src, dst);
            dst.binding_identifier(span, name)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for IdentifierName<SrcB> {
        type Cloned = IdentifierName<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let name = self.name(src).clone_into_ast(src, dst);
            dst.identifier_name(span, name)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for LabelIdentifier<SrcB> {
        type Cloned = LabelIdentifier<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let name = self.name(src).clone_into_ast(src, dst);
            dst.label_identifier(span, name)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for AssignmentPattern<SrcB> {
        type Cloned = AssignmentPattern<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let left = self.left(src).clone_into_ast(src, dst);
            let right = self.right(src).clone_into_ast(src, dst);
            dst.assignment_pattern(span, left, right)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for BindingRestElement<SrcB> {
        type Cloned = BindingRestElement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let argument = self.argument(src).clone_into_ast(src, dst);
            dst.binding_rest_element(span, argument)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ArrayPattern<SrcB> {
        type Cloned = ArrayPattern<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let elements = self.elements(src).clone_into_ast(src, dst);
            let rest = self.rest(src).clone_into_ast(src, dst);
            dst.array_pattern(span, elements, rest)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ObjectPattern<SrcB> {
        type Cloned = ObjectPattern<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let properties = self.properties(src).clone_into_ast(src, dst);
            let rest = self.rest(src).clone_into_ast(src, dst);
            dst.object_pattern(span, properties, rest)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for BindingProperty<SrcB> {
        type Cloned = BindingProperty<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let key = self.key(src).clone_into_ast(src, dst);
            let value = self.value(src).clone_into_ast(src, dst);
            let shorthand = self.shorthand(src).clone_into_ast(src, dst);
            let computed = self.computed(src).clone_into_ast(src, dst);
            dst.binding_property(span, key, value, shorthand, computed)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for BinaryExpression<SrcB> {
        type Cloned = BinaryExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let left = self.left(src).clone_into_ast(src, dst);
            let right = self.right(src).clone_into_ast(src, dst);
            let operator = self.operator(src).clone_into_ast(src, dst);
            dst.binary_expression(span, left, right, operator)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for LogicalExpression<SrcB> {
        type Cloned = LogicalExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let left = self.left(src).clone_into_ast(src, dst);
            let right = self.right(src).clone_into_ast(src, dst);
            let operator = self.operator(src).clone_into_ast(src, dst);
            dst.logical_expression(span, left, right, operator)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ConditionalExpression<SrcB> {
        type Cloned = ConditionalExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let test = self.test(src).clone_into_ast(src, dst);
            let consequent = self.consequent(src).clone_into_ast(src, dst);
            let alternate = self.alternate(src).clone_into_ast(src, dst);
            dst.conditional_expression(span, test, consequent, alternate)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for UnaryExpression<SrcB> {
        type Cloned = UnaryExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let argument = self.argument(src).clone_into_ast(src, dst);
            let operator = self.operator(src).clone_into_ast(src, dst);
            dst.unary_expression(span, argument, operator)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for UpdateExpression<SrcB> {
        type Cloned = UpdateExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let argument = self.argument(src).clone_into_ast(src, dst);
            let operator = self.operator(src).clone_into_ast(src, dst);
            let prefix = self.prefix(src).clone_into_ast(src, dst);
            dst.update_expression(span, argument, operator, prefix)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for AssignmentExpression<SrcB> {
        type Cloned = AssignmentExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let left = self.left(src).clone_into_ast(src, dst);
            let right = self.right(src).clone_into_ast(src, dst);
            let operator = self.operator(src).clone_into_ast(src, dst);
            dst.assignment_expression(span, left, right, operator)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for VariableDeclaration<SrcB> {
        type Cloned = VariableDeclaration<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let kind = self.kind(src).clone_into_ast(src, dst);
            let declarators = self.declarators(src).clone_into_ast(src, dst);
            let declare = self.declare(src).clone_into_ast(src, dst);
            dst.variable_declaration(span, kind, declarators, declare)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for VariableDeclarator<SrcB> {
        type Cloned = VariableDeclarator<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let id = self.id(src).clone_into_ast(src, dst);
            let type_annotation = self.type_annotation(src).clone_into_ast(src, dst);
            let init = self.init(src).clone_into_ast(src, dst);
            let definite = self.definite(src).clone_into_ast(src, dst);
            dst.variable_declarator(span, id, type_annotation, init, definite)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for IfStatement<SrcB> {
        type Cloned = IfStatement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let test = self.test(src).clone_into_ast(src, dst);
            let consequent = self.consequent(src).clone_into_ast(src, dst);
            let alternate = self.alternate(src).clone_into_ast(src, dst);
            dst.if_statement(span, test, consequent, alternate)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for SwitchStatement<SrcB> {
        type Cloned = SwitchStatement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let discriminant = self.discriminant(src).clone_into_ast(src, dst);
            let cases = self.cases(src).clone_into_ast(src, dst);
            dst.switch_statement(span, discriminant, cases)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for SwitchCase<SrcB> {
        type Cloned = SwitchCase<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let test = self.test(src).clone_into_ast(src, dst);
            let consequent = self.consequent(src).clone_into_ast(src, dst);
            dst.switch_case(span, test, consequent)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ForStatement<SrcB> {
        type Cloned = ForStatement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let init = self.init(src).clone_into_ast(src, dst);
            let test = self.test(src).clone_into_ast(src, dst);
            let update = self.update(src).clone_into_ast(src, dst);
            let body = self.body(src).clone_into_ast(src, dst);
            dst.for_statement(span, init, test, update, body)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ForInStatement<SrcB> {
        type Cloned = ForInStatement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let left = self.left(src).clone_into_ast(src, dst);
            let right = self.right(src).clone_into_ast(src, dst);
            let body = self.body(src).clone_into_ast(src, dst);
            dst.for_in_statement(span, left, right, body)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ForOfStatement<SrcB> {
        type Cloned = ForOfStatement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let left = self.left(src).clone_into_ast(src, dst);
            let right = self.right(src).clone_into_ast(src, dst);
            let body = self.body(src).clone_into_ast(src, dst);
            let r#await = self.r#await(src).clone_into_ast(src, dst);
            dst.for_of_statement(span, left, right, body, r#await)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TryStatement<SrcB> {
        type Cloned = TryStatement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let block = self.block(src).clone_into_ast(src, dst);
            let handler = self.handler(src).clone_into_ast(src, dst);
            let finalizer = self.finalizer(src).clone_into_ast(src, dst);
            dst.try_statement(span, block, handler, finalizer)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for CatchClause<SrcB> {
        type Cloned = CatchClause<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let param = self.param(src).clone_into_ast(src, dst);
            let type_annotation = self.type_annotation(src).clone_into_ast(src, dst);
            let body = self.body(src).clone_into_ast(src, dst);
            dst.catch_clause(span, param, type_annotation, body)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for BreakStatement<SrcB> {
        type Cloned = BreakStatement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let label = self.label(src).clone_into_ast(src, dst);
            dst.break_statement(span, label)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ContinueStatement<SrcB> {
        type Cloned = ContinueStatement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let label = self.label(src).clone_into_ast(src, dst);
            dst.continue_statement(span, label)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for LabeledStatement<SrcB> {
        type Cloned = LabeledStatement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let label = self.label(src).clone_into_ast(src, dst);
            let body = self.body(src).clone_into_ast(src, dst);
            dst.labeled_statement(span, label, body)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ExpressionStatement<SrcB> {
        type Cloned = ExpressionStatement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let expression = self.expression(src).clone_into_ast(src, dst);
            dst.expression_statement(span, expression)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ReturnStatement<SrcB> {
        type Cloned = ReturnStatement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let argument = self.argument(src).clone_into_ast(src, dst);
            dst.return_statement(span, argument)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ThrowStatement<SrcB> {
        type Cloned = ThrowStatement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let argument = self.argument(src).clone_into_ast(src, dst);
            dst.throw_statement(span, argument)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for DebuggerStatement<SrcB> {
        type Cloned = DebuggerStatement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            dst.debugger_statement(span)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for EmptyStatement<SrcB> {
        type Cloned = EmptyStatement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            dst.empty_statement(span)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for Directive<SrcB> {
        type Cloned = Directive<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let expression = self.expression(src).clone_into_ast(src, dst);
            let value = self.value(src).clone_into_ast(src, dst);
            dst.directive(span, expression, value)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for Decorator<SrcB> {
        type Cloned = Decorator<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let expression = self.expression(src).clone_into_ast(src, dst);
            dst.decorator(span, expression)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for Class<SrcB> {
        type Cloned = Class<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let class_type = self.class_type(src).clone_into_ast(src, dst);
            let decorators = self.decorators(src).clone_into_ast(src, dst);
            let id = self.id(src).clone_into_ast(src, dst);
            let type_parameters = self.type_parameters(src).clone_into_ast(src, dst);
            let super_class = self.super_class(src).clone_into_ast(src, dst);
            let super_type_arguments = self.super_type_arguments(src).clone_into_ast(src, dst);
            let implements = self.implements(src).clone_into_ast(src, dst);
            let body = self.body(src).clone_into_ast(src, dst);
            let r#abstract = self.r#abstract(src).clone_into_ast(src, dst);
            let declare = self.declare(src).clone_into_ast(src, dst);
            dst.class(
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
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ClassBody<SrcB> {
        type Cloned = ClassBody<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let body = self.body(src).clone_into_ast(src, dst);
            dst.class_body(span, body)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for MethodDefinition<SrcB> {
        type Cloned = MethodDefinition<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let decorators = self.decorators(src).clone_into_ast(src, dst);
            let key = self.key(src).clone_into_ast(src, dst);
            let value = self.value(src).clone_into_ast(src, dst);
            let kind = self.kind(src).clone_into_ast(src, dst);
            let computed = self.computed(src).clone_into_ast(src, dst);
            let r#static = self.r#static(src).clone_into_ast(src, dst);
            let r#override = self.r#override(src).clone_into_ast(src, dst);
            let optional = self.optional(src).clone_into_ast(src, dst);
            let r#abstract = self.r#abstract(src).clone_into_ast(src, dst);
            let accessibility = self.accessibility(src).clone_into_ast(src, dst);
            dst.method_definition(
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
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for PropertyDefinition<SrcB> {
        type Cloned = PropertyDefinition<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let decorators = self.decorators(src).clone_into_ast(src, dst);
            let key = self.key(src).clone_into_ast(src, dst);
            let type_annotation = self.type_annotation(src).clone_into_ast(src, dst);
            let value = self.value(src).clone_into_ast(src, dst);
            let computed = self.computed(src).clone_into_ast(src, dst);
            let r#static = self.r#static(src).clone_into_ast(src, dst);
            let accessor = self.accessor(src).clone_into_ast(src, dst);
            let declare = self.declare(src).clone_into_ast(src, dst);
            let r#override = self.r#override(src).clone_into_ast(src, dst);
            let optional = self.optional(src).clone_into_ast(src, dst);
            let definite = self.definite(src).clone_into_ast(src, dst);
            let readonly = self.readonly(src).clone_into_ast(src, dst);
            let r#abstract = self.r#abstract(src).clone_into_ast(src, dst);
            let accessibility = self.accessibility(src).clone_into_ast(src, dst);
            dst.property_definition(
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
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for StaticBlock<SrcB> {
        type Cloned = StaticBlock<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let body = self.body(src).clone_into_ast(src, dst);
            dst.static_block(span, body)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for Function<SrcB> {
        type Cloned = Function<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let function_type = self.function_type(src).clone_into_ast(src, dst);
            let id = self.id(src).clone_into_ast(src, dst);
            let type_parameters = self.type_parameters(src).clone_into_ast(src, dst);
            let this_param = self.this_param(src).clone_into_ast(src, dst);
            let params = self.params(src).clone_into_ast(src, dst);
            let return_type = self.return_type(src).clone_into_ast(src, dst);
            let body = self.body(src).clone_into_ast(src, dst);
            let generator = self.generator(src).clone_into_ast(src, dst);
            let r#async = self.r#async(src).clone_into_ast(src, dst);
            let cloned = dst.function(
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
            if self.no_side_effects(src) {
                cloned.set_no_side_effects(dst, true);
            }
            cloned
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for FunctionBody<SrcB> {
        type Cloned = FunctionBody<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let directives = self.directives(src).clone_into_ast(src, dst);
            let body = self.body(src).clone_into_ast(src, dst);
            dst.function_body(span, directives, body)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for BlockStatement<SrcB> {
        type Cloned = BlockStatement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let body = self.body(src).clone_into_ast(src, dst);
            dst.block_statement(span, body)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for WhileStatement<SrcB> {
        type Cloned = WhileStatement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let test = self.test(src).clone_into_ast(src, dst);
            let body = self.body(src).clone_into_ast(src, dst);
            dst.while_statement(span, test, body)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for DoWhileStatement<SrcB> {
        type Cloned = DoWhileStatement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let body = self.body(src).clone_into_ast(src, dst);
            let test = self.test(src).clone_into_ast(src, dst);
            dst.do_while_statement(span, body, test)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for WithStatement<SrcB> {
        type Cloned = WithStatement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let object = self.object(src).clone_into_ast(src, dst);
            let body = self.body(src).clone_into_ast(src, dst);
            dst.with_statement(span, object, body)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for FormalParameters<SrcB> {
        type Cloned = FormalParameters<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let items = self.items(src).clone_into_ast(src, dst);
            let rest = self.rest(src).clone_into_ast(src, dst);
            let kind = self.kind(src).clone_into_ast(src, dst);
            dst.formal_parameters(span, items, rest, kind)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for FormalParameter<SrcB> {
        type Cloned = FormalParameter<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let decorators = self.decorators(src).clone_into_ast(src, dst);
            let pattern = self.pattern(src).clone_into_ast(src, dst);
            let type_annotation = self.type_annotation(src).clone_into_ast(src, dst);
            let initializer = self.initializer(src).clone_into_ast(src, dst);
            let optional = self.optional(src).clone_into_ast(src, dst);
            dst.formal_parameter(
                span,
                decorators,
                pattern,
                type_annotation,
                initializer,
                optional,
            )
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for FormalParameterRest<SrcB> {
        type Cloned = FormalParameterRest<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let decorators = self.decorators(src).clone_into_ast(src, dst);
            let argument = self.argument(src).clone_into_ast(src, dst);
            let type_annotation = self.type_annotation(src).clone_into_ast(src, dst);
            dst.formal_parameter_rest(span, decorators, argument, type_annotation)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ArrayExpression<SrcB> {
        type Cloned = ArrayExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let elements = self.elements(src).clone_into_ast(src, dst);
            dst.array_expression(span, elements)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ObjectExpression<SrcB> {
        type Cloned = ObjectExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let properties = self.properties(src).clone_into_ast(src, dst);
            dst.object_expression(span, properties)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for SpreadElement<SrcB> {
        type Cloned = SpreadElement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let argument = self.argument(src).clone_into_ast(src, dst);
            dst.spread_element(span, argument)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ObjectProperty<SrcB> {
        type Cloned = ObjectProperty<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let key = self.key(src).clone_into_ast(src, dst);
            let value = self.value(src).clone_into_ast(src, dst);
            let kind = self.kind(src).clone_into_ast(src, dst);
            let method = self.method(src).clone_into_ast(src, dst);
            let shorthand = self.shorthand(src).clone_into_ast(src, dst);
            let computed = self.computed(src).clone_into_ast(src, dst);
            dst.object_property(span, key, value, kind, method, shorthand, computed)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ParenthesizedExpression<SrcB> {
        type Cloned = ParenthesizedExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let expression = self.expression(src).clone_into_ast(src, dst);
            dst.parenthesized_expression(span, expression)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ArrowFunctionExpression<SrcB> {
        type Cloned = ArrowFunctionExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let expression = self.expression(src).clone_into_ast(src, dst);
            let r#async = self.r#async(src).clone_into_ast(src, dst);
            let type_parameters = self.type_parameters(src).clone_into_ast(src, dst);
            let params = self.params(src).clone_into_ast(src, dst);
            let return_type = self.return_type(src).clone_into_ast(src, dst);
            let body = self.body(src).clone_into_ast(src, dst);
            let cloned = dst.arrow_function_expression(
                span,
                expression,
                r#async,
                type_parameters,
                params,
                return_type,
                body,
            );
            if self.no_side_effects(src) {
                cloned.set_no_side_effects(dst, true);
            }
            cloned
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for SequenceExpression<SrcB> {
        type Cloned = SequenceExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let expressions = self.expressions(src).clone_into_ast(src, dst);
            dst.sequence_expression(span, expressions)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for MemberExpression<SrcB> {
        type Cloned = MemberExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let object = self.object(src).clone_into_ast(src, dst);
            let property = self.property(src).clone_into_ast(src, dst);
            let computed = self.computed(src).clone_into_ast(src, dst);
            let optional = self.optional(src).clone_into_ast(src, dst);
            dst.member_expression(span, object, property, computed, optional)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for CallExpression<SrcB> {
        type Cloned = CallExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let callee = self.callee(src).clone_into_ast(src, dst);
            let type_arguments = self.type_arguments(src).clone_into_ast(src, dst);
            let arguments = self.arguments(src).clone_into_ast(src, dst);
            let optional = self.optional(src).clone_into_ast(src, dst);
            let cloned = dst.call_expression(span, callee, type_arguments, arguments, optional);
            if self.pure(src) {
                cloned.set_pure(dst, true);
            }
            if self.noinline(src) {
                cloned.set_noinline(dst, true);
            }
            cloned
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ChainExpression<SrcB> {
        type Cloned = ChainExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let expression = self.expression(src).clone_into_ast(src, dst);
            dst.chain_expression(span, expression)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TaggedTemplateExpression<SrcB> {
        type Cloned = TaggedTemplateExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let tag = self.tag(src).clone_into_ast(src, dst);
            let type_arguments = self.type_arguments(src).clone_into_ast(src, dst);
            let quasi = self.quasi(src).clone_into_ast(src, dst);
            let cloned = dst.tagged_template_expression(span, tag, type_arguments, quasi);
            if self.pure(src) {
                cloned.set_pure(dst, true);
            }
            cloned
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for NewExpression<SrcB> {
        type Cloned = NewExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let callee = self.callee(src).clone_into_ast(src, dst);
            let type_arguments = self.type_arguments(src).clone_into_ast(src, dst);
            let arguments = self.arguments(src).clone_into_ast(src, dst);
            let cloned = dst.new_expression(span, callee, type_arguments, arguments);
            if self.pure(src) {
                cloned.set_pure(dst, true);
            }
            cloned
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for AwaitExpression<SrcB> {
        type Cloned = AwaitExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let argument = self.argument(src).clone_into_ast(src, dst);
            dst.await_expression(span, argument)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for YieldExpression<SrcB> {
        type Cloned = YieldExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let argument = self.argument(src).clone_into_ast(src, dst);
            let delegate = self.delegate(src).clone_into_ast(src, dst);
            dst.yield_expression(span, argument, delegate)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for MetaProperty<SrcB> {
        type Cloned = MetaProperty<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let meta = self.meta(src).clone_into_ast(src, dst);
            let property = self.property(src).clone_into_ast(src, dst);
            dst.meta_property(span, meta, property)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ImportExpression<SrcB> {
        type Cloned = ImportExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let source = self.source(src).clone_into_ast(src, dst);
            let options = self.options(src).clone_into_ast(src, dst);
            let phase = self.phase(src).clone_into_ast(src, dst);
            let sync = self.sync(src).clone_into_ast(src, dst);
            dst.import_expression(span, source, options, phase, sync)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ImportDeclaration<SrcB> {
        type Cloned = ImportDeclaration<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let specifiers = self.specifiers(src).clone_into_ast(src, dst);
            let source = self.source(src).clone_into_ast(src, dst);
            let attributes = self.attributes(src).clone_into_ast(src, dst);
            let phase = self.phase(src).clone_into_ast(src, dst);
            let import_kind = self.import_kind(src).clone_into_ast(src, dst);
            dst.import_declaration(span, specifiers, source, attributes, phase, import_kind)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ImportSpecifier<SrcB> {
        type Cloned = ImportSpecifier<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let imported = self.imported(src).clone_into_ast(src, dst);
            let local = self.local(src).clone_into_ast(src, dst);
            let import_kind = self.import_kind(src).clone_into_ast(src, dst);
            dst.import_specifier(span, imported, local, import_kind)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ImportDefaultSpecifier<SrcB> {
        type Cloned = ImportDefaultSpecifier<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let local = self.local(src).clone_into_ast(src, dst);
            dst.import_default_specifier(span, local)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ImportNamespaceSpecifier<SrcB> {
        type Cloned = ImportNamespaceSpecifier<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let local = self.local(src).clone_into_ast(src, dst);
            dst.import_namespace_specifier(span, local)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ImportAttribute<SrcB> {
        type Cloned = ImportAttribute<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let key = self.key(src).clone_into_ast(src, dst);
            let value = self.value(src).clone_into_ast(src, dst);
            dst.import_attribute(span, key, value)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ExportNamedDeclaration<SrcB> {
        type Cloned = ExportNamedDeclaration<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let declaration = self.declaration(src).clone_into_ast(src, dst);
            let specifiers = self.specifiers(src).clone_into_ast(src, dst);
            let source = self.source(src).clone_into_ast(src, dst);
            let attributes = self.attributes(src).clone_into_ast(src, dst);
            let export_kind = self.export_kind(src).clone_into_ast(src, dst);
            dst.export_named_declaration(
                span,
                declaration,
                specifiers,
                source,
                attributes,
                export_kind,
            )
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ExportDefaultDeclaration<SrcB> {
        type Cloned = ExportDefaultDeclaration<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let declaration = self.declaration(src).clone_into_ast(src, dst);
            dst.export_default_declaration(span, declaration)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ExportAllDeclaration<SrcB> {
        type Cloned = ExportAllDeclaration<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let exported = self.exported(src).clone_into_ast(src, dst);
            let source = self.source(src).clone_into_ast(src, dst);
            let attributes = self.attributes(src).clone_into_ast(src, dst);
            let export_kind = self.export_kind(src).clone_into_ast(src, dst);
            dst.export_all_declaration(span, exported, source, attributes, export_kind)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for ExportSpecifier<SrcB> {
        type Cloned = ExportSpecifier<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let local = self.local(src).clone_into_ast(src, dst);
            let exported = self.exported(src).clone_into_ast(src, dst);
            let export_kind = self.export_kind(src).clone_into_ast(src, dst);
            dst.export_specifier(span, local, exported, export_kind)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for Hashbang<SrcB> {
        type Cloned = Hashbang<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let value = self.value(src).clone_into_ast(src, dst);
            dst.hashbang(span, value)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsType<SrcB> {
        type Cloned = TsType<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::TsAnyKeyword => {
                    TsType::TsAnyKeyword(TsAnyKeyword(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsUnknownKeyword => {
                    TsType::TsUnknownKeyword(TsUnknownKeyword(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsNeverKeyword => {
                    TsType::TsNeverKeyword(TsNeverKeyword(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsVoidKeyword => {
                    TsType::TsVoidKeyword(TsVoidKeyword(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsNullKeyword => {
                    TsType::TsNullKeyword(TsNullKeyword(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsUndefinedKeyword => {
                    TsType::TsUndefinedKeyword(TsUndefinedKeyword(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsStringKeyword => {
                    TsType::TsStringKeyword(TsStringKeyword(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsNumberKeyword => {
                    TsType::TsNumberKeyword(TsNumberKeyword(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsBigIntKeyword => {
                    TsType::TsBigIntKeyword(TsBigIntKeyword(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsBooleanKeyword => {
                    TsType::TsBooleanKeyword(TsBooleanKeyword(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsSymbolKeyword => {
                    TsType::TsSymbolKeyword(TsSymbolKeyword(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsObjectKeyword => {
                    TsType::TsObjectKeyword(TsObjectKeyword(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsIntrinsicKeyword => {
                    TsType::TsIntrinsicKeyword(TsIntrinsicKeyword(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsThisType => {
                    TsType::TsThisType(TsThisType(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsTypeReference => {
                    TsType::TsTypeReference(TsTypeReference(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsTypeQuery => {
                    TsType::TsTypeQuery(TsTypeQuery(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsImportType => {
                    TsType::TsImportType(TsImportType(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsLiteralType => {
                    TsType::TsLiteralType(TsLiteralType(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsTemplateLiteralType => TsType::TsTemplateLiteralType(
                    TsTemplateLiteralType(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsArrayType => {
                    TsType::TsArrayType(TsArrayType(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsIndexedAccessType => TsType::TsIndexedAccessType(
                    TsIndexedAccessType(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsTupleType => {
                    TsType::TsTupleType(TsTupleType(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsOptionalType => {
                    TsType::TsOptionalType(TsOptionalType(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsRestType => {
                    TsType::TsRestType(TsRestType(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsJsDocNullableType => TsType::TsJsDocNullableType(
                    TsJsDocNullableType(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsJsDocNonNullableType => TsType::TsJsDocNonNullableType(
                    TsJsDocNonNullableType(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsJsDocUnknownType => {
                    TsType::TsJsDocUnknownType(TsJsDocUnknownType(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsUnionType => {
                    TsType::TsUnionType(TsUnionType(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsIntersectionType => {
                    TsType::TsIntersectionType(TsIntersectionType(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsConditionalType => {
                    TsType::TsConditionalType(TsConditionalType(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsInferType => {
                    TsType::TsInferType(TsInferType(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsTypeOperator => {
                    TsType::TsTypeOperator(TsTypeOperator(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsParenthesizedType => TsType::TsParenthesizedType(
                    TsParenthesizedType(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsFunctionType => {
                    TsType::TsFunctionType(TsFunctionType(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsConstructorType => {
                    TsType::TsConstructorType(TsConstructorType(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsTypePredicate => {
                    TsType::TsTypePredicate(TsTypePredicate(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsTypeLiteral => {
                    TsType::TsTypeLiteral(TsTypeLiteral(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsMappedType => {
                    TsType::TsMappedType(TsMappedType(self.0).clone_into_ast(src, dst))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsTypeName<SrcB> {
        type Cloned = TsTypeName<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierReference => TsTypeName::IdentifierReference(
                    IdentifierReference(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsQualifiedName => {
                    TsTypeName::TsQualifiedName(TsQualifiedName(self.0).clone_into_ast(src, dst))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsQualifiedNameLeft<SrcB> {
        type Cloned = TsQualifiedNameLeft<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierReference => TsQualifiedNameLeft::IdentifierReference(
                    IdentifierReference(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::IdentifierName => TsQualifiedNameLeft::IdentifierName(
                    IdentifierName(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::BindingIdentifier => TsQualifiedNameLeft::BindingIdentifier(
                    BindingIdentifier(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::ThisExpression => TsQualifiedNameLeft::ThisExpression(
                    ThisExpression(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsQualifiedName => TsQualifiedNameLeft::TsQualifiedName(
                    TsQualifiedName(self.0).clone_into_ast(src, dst),
                ),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsImportTypeQualifier<SrcB> {
        type Cloned = TsImportTypeQualifier<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierName => TsImportTypeQualifier::IdentifierName(
                    IdentifierName(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsQualifiedName => TsImportTypeQualifier::TsQualifiedName(
                    TsQualifiedName(self.0).clone_into_ast(src, dst),
                ),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsTypeQueryExprName<SrcB> {
        type Cloned = TsTypeQueryExprName<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierReference | NodeKind::TsQualifiedName => {
                    TsTypeQueryExprName::TsTypeName(TsTypeName(self.0).clone_into_ast(src, dst))
                }
                NodeKind::ThisExpression => TsTypeQueryExprName::ThisExpression(
                    ThisExpression(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsImportType => {
                    TsTypeQueryExprName::TsImportType(TsImportType(self.0).clone_into_ast(src, dst))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsLiteral<SrcB> {
        type Cloned = TsLiteral<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::StringLiteral => {
                    TsLiteral::StringLiteral(StringLiteral(self.0).clone_into_ast(src, dst))
                }
                NodeKind::NumericLiteral => {
                    TsLiteral::NumericLiteral(NumericLiteral(self.0).clone_into_ast(src, dst))
                }
                NodeKind::BigIntLiteral => {
                    TsLiteral::BigIntLiteral(BigIntLiteral(self.0).clone_into_ast(src, dst))
                }
                NodeKind::BooleanLiteral => {
                    TsLiteral::BooleanLiteral(BooleanLiteral(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TemplateLiteral => {
                    TsLiteral::TemplateLiteral(TemplateLiteral(self.0).clone_into_ast(src, dst))
                }
                NodeKind::UnaryExpression => {
                    TsLiteral::UnaryExpression(UnaryExpression(self.0).clone_into_ast(src, dst))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsTupleElement<SrcB> {
        type Cloned = TsTupleElement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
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
                | NodeKind::TsMappedType => {
                    TsTupleElement::TsType(TsType(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsNamedTupleMember => TsTupleElement::TsNamedTupleMember(
                    TsNamedTupleMember(self.0).clone_into_ast(src, dst),
                ),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsTypeElement<SrcB> {
        type Cloned = TsTypeElement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::TsPropertySignature => TsTypeElement::TsPropertySignature(
                    TsPropertySignature(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsMethodSignature => TsTypeElement::TsMethodSignature(
                    TsMethodSignature(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsCallSignatureDeclaration => TsTypeElement::TsCallSignatureDeclaration(
                    TsCallSignatureDeclaration(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsConstructSignatureDeclaration => {
                    TsTypeElement::TsConstructSignatureDeclaration(
                        TsConstructSignatureDeclaration(self.0).clone_into_ast(src, dst),
                    )
                }
                NodeKind::TsIndexSignature => TsTypeElement::TsIndexSignature(
                    TsIndexSignature(self.0).clone_into_ast(src, dst),
                ),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsTypePredicateName<SrcB> {
        type Cloned = TsTypePredicateName<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierName => TsTypePredicateName::IdentifierName(
                    IdentifierName(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::TsThisType => {
                    TsTypePredicateName::TsThisType(TsThisType(self.0).clone_into_ast(src, dst))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsEnumMemberName<SrcB> {
        type Cloned = TsEnumMemberName<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierName => TsEnumMemberName::IdentifierName(
                    IdentifierName(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::StringLiteral => {
                    TsEnumMemberName::StringLiteral(StringLiteral(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TemplateLiteral => TsEnumMemberName::TemplateLiteral(
                    TemplateLiteral(self.0).clone_into_ast(src, dst),
                ),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsModuleName<SrcB> {
        type Cloned = TsModuleName<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::BindingIdentifier => TsModuleName::BindingIdentifier(
                    BindingIdentifier(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::StringLiteral => {
                    TsModuleName::StringLiteral(StringLiteral(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsQualifiedName => {
                    TsModuleName::TsQualifiedName(TsQualifiedName(self.0).clone_into_ast(src, dst))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsModuleBody<SrcB> {
        type Cloned = TsModuleBody<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::TsModuleBlock => {
                    TsModuleBody::TsModuleBlock(TsModuleBlock(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsModuleDeclaration => TsModuleBody::TsModuleDeclaration(
                    TsModuleDeclaration(self.0).clone_into_ast(src, dst),
                ),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsModuleReference<SrcB> {
        type Cloned = TsModuleReference<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::IdentifierReference | NodeKind::TsQualifiedName => {
                    TsModuleReference::TsTypeName(TsTypeName(self.0).clone_into_ast(src, dst))
                }
                NodeKind::TsExternalModuleReference => {
                    TsModuleReference::TsExternalModuleReference(
                        TsExternalModuleReference(self.0).clone_into_ast(src, dst),
                    )
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsFunction<SrcB> {
        type Cloned = TsFunction<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let id = self.id(src).clone_into_ast(src, dst);
            let type_parameters = self.type_parameters(src).clone_into_ast(src, dst);
            let this_param = self.this_param(src).clone_into_ast(src, dst);
            let params = self.params(src).clone_into_ast(src, dst);
            let return_type = self.return_type(src).clone_into_ast(src, dst);
            let generator = self.generator(src).clone_into_ast(src, dst);
            let r#async = self.r#async(src).clone_into_ast(src, dst);
            let declare = self.declare(src).clone_into_ast(src, dst);
            dst.ts_function(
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
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsMethodDefinition<SrcB> {
        type Cloned = TsMethodDefinition<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let decorators = self.decorators(src).clone_into_ast(src, dst);
            let key = self.key(src).clone_into_ast(src, dst);
            let value = self.value(src).clone_into_ast(src, dst);
            let kind = self.kind(src).clone_into_ast(src, dst);
            let computed = self.computed(src).clone_into_ast(src, dst);
            let r#static = self.r#static(src).clone_into_ast(src, dst);
            let r#override = self.r#override(src).clone_into_ast(src, dst);
            let optional = self.optional(src).clone_into_ast(src, dst);
            let r#abstract = self.r#abstract(src).clone_into_ast(src, dst);
            let accessibility = self.accessibility(src).clone_into_ast(src, dst);
            dst.ts_method_definition(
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
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsTypeAnnotation<SrcB> {
        type Cloned = TsTypeAnnotation<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let type_annotation = self.type_annotation(src).clone_into_ast(src, dst);
            dst.ts_type_annotation(span, type_annotation)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsAnyKeyword<SrcB> {
        type Cloned = TsAnyKeyword<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            dst.ts_any_keyword(span)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsUnknownKeyword<SrcB> {
        type Cloned = TsUnknownKeyword<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            dst.ts_unknown_keyword(span)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsNeverKeyword<SrcB> {
        type Cloned = TsNeverKeyword<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            dst.ts_never_keyword(span)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsVoidKeyword<SrcB> {
        type Cloned = TsVoidKeyword<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            dst.ts_void_keyword(span)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsNullKeyword<SrcB> {
        type Cloned = TsNullKeyword<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            dst.ts_null_keyword(span)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsUndefinedKeyword<SrcB> {
        type Cloned = TsUndefinedKeyword<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            dst.ts_undefined_keyword(span)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsStringKeyword<SrcB> {
        type Cloned = TsStringKeyword<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            dst.ts_string_keyword(span)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsNumberKeyword<SrcB> {
        type Cloned = TsNumberKeyword<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            dst.ts_number_keyword(span)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsBigIntKeyword<SrcB> {
        type Cloned = TsBigIntKeyword<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            dst.ts_big_int_keyword(span)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsBooleanKeyword<SrcB> {
        type Cloned = TsBooleanKeyword<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            dst.ts_boolean_keyword(span)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsSymbolKeyword<SrcB> {
        type Cloned = TsSymbolKeyword<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            dst.ts_symbol_keyword(span)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsObjectKeyword<SrcB> {
        type Cloned = TsObjectKeyword<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            dst.ts_object_keyword(span)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsIntrinsicKeyword<SrcB> {
        type Cloned = TsIntrinsicKeyword<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            dst.ts_intrinsic_keyword(span)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsThisType<SrcB> {
        type Cloned = TsThisType<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            dst.ts_this_type(span)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsTypeReference<SrcB> {
        type Cloned = TsTypeReference<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let type_name = self.type_name(src).clone_into_ast(src, dst);
            let type_arguments = self.type_arguments(src).clone_into_ast(src, dst);
            dst.ts_type_reference(span, type_name, type_arguments)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsQualifiedName<SrcB> {
        type Cloned = TsQualifiedName<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let left = self.left(src).clone_into_ast(src, dst);
            let right = self.right(src).clone_into_ast(src, dst);
            dst.ts_qualified_name(span, left, right)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsTypeQuery<SrcB> {
        type Cloned = TsTypeQuery<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let expr_name = self.expr_name(src).clone_into_ast(src, dst);
            let type_arguments = self.type_arguments(src).clone_into_ast(src, dst);
            dst.ts_type_query(span, expr_name, type_arguments)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsImportType<SrcB> {
        type Cloned = TsImportType<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let source = self.source(src).clone_into_ast(src, dst);
            let options = self.options(src).clone_into_ast(src, dst);
            let qualifier = self.qualifier(src).clone_into_ast(src, dst);
            let type_arguments = self.type_arguments(src).clone_into_ast(src, dst);
            dst.ts_import_type(span, source, options, qualifier, type_arguments)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsTypeParameter<SrcB> {
        type Cloned = TsTypeParameter<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let name = self.name(src).clone_into_ast(src, dst);
            let constraint = self.constraint(src).clone_into_ast(src, dst);
            let default = self.default(src).clone_into_ast(src, dst);
            let r#in = self.r#in(src).clone_into_ast(src, dst);
            let out = self.out(src).clone_into_ast(src, dst);
            let r#const = self.r#const(src).clone_into_ast(src, dst);
            dst.ts_type_parameter(span, name, constraint, default, r#in, out, r#const)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsTypeParameterDeclaration<SrcB> {
        type Cloned = TsTypeParameterDeclaration<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let params = self.params(src).clone_into_ast(src, dst);
            dst.ts_type_parameter_declaration(span, params)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsTypeParameterInstantiation<SrcB> {
        type Cloned = TsTypeParameterInstantiation<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let params = self.params(src).clone_into_ast(src, dst);
            dst.ts_type_parameter_instantiation(span, params)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsLiteralType<SrcB> {
        type Cloned = TsLiteralType<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let literal = self.literal(src).clone_into_ast(src, dst);
            dst.ts_literal_type(span, literal)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsTemplateLiteralType<SrcB> {
        type Cloned = TsTemplateLiteralType<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let quasis = self.quasis(src).clone_into_ast(src, dst);
            let types = self.types(src).clone_into_ast(src, dst);
            dst.ts_template_literal_type(span, quasis, types)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsArrayType<SrcB> {
        type Cloned = TsArrayType<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let element_type = self.element_type(src).clone_into_ast(src, dst);
            dst.ts_array_type(span, element_type)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsIndexedAccessType<SrcB> {
        type Cloned = TsIndexedAccessType<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let object_type = self.object_type(src).clone_into_ast(src, dst);
            let index_type = self.index_type(src).clone_into_ast(src, dst);
            dst.ts_indexed_access_type(span, object_type, index_type)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsTupleType<SrcB> {
        type Cloned = TsTupleType<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let element_types = self.element_types(src).clone_into_ast(src, dst);
            dst.ts_tuple_type(span, element_types)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsNamedTupleMember<SrcB> {
        type Cloned = TsNamedTupleMember<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let label = self.label(src).clone_into_ast(src, dst);
            let element_type = self.element_type(src).clone_into_ast(src, dst);
            let optional = self.optional(src).clone_into_ast(src, dst);
            dst.ts_named_tuple_member(span, label, element_type, optional)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsOptionalType<SrcB> {
        type Cloned = TsOptionalType<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let type_annotation = self.type_annotation(src).clone_into_ast(src, dst);
            dst.ts_optional_type(span, type_annotation)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsRestType<SrcB> {
        type Cloned = TsRestType<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let type_annotation = self.type_annotation(src).clone_into_ast(src, dst);
            dst.ts_rest_type(span, type_annotation)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsJsDocNullableType<SrcB> {
        type Cloned = TsJsDocNullableType<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let type_annotation = self.type_annotation(src).clone_into_ast(src, dst);
            let postfix = self.postfix(src).clone_into_ast(src, dst);
            dst.ts_js_doc_nullable_type(span, type_annotation, postfix)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsJsDocNonNullableType<SrcB> {
        type Cloned = TsJsDocNonNullableType<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let type_annotation = self.type_annotation(src).clone_into_ast(src, dst);
            let postfix = self.postfix(src).clone_into_ast(src, dst);
            dst.ts_js_doc_non_nullable_type(span, type_annotation, postfix)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsJsDocUnknownType<SrcB> {
        type Cloned = TsJsDocUnknownType<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            dst.ts_js_doc_unknown_type(span)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsUnionType<SrcB> {
        type Cloned = TsUnionType<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let types = self.types(src).clone_into_ast(src, dst);
            dst.ts_union_type(span, types)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsIntersectionType<SrcB> {
        type Cloned = TsIntersectionType<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let types = self.types(src).clone_into_ast(src, dst);
            dst.ts_intersection_type(span, types)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsConditionalType<SrcB> {
        type Cloned = TsConditionalType<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let check_type = self.check_type(src).clone_into_ast(src, dst);
            let extends_type = self.extends_type(src).clone_into_ast(src, dst);
            let true_type = self.true_type(src).clone_into_ast(src, dst);
            let false_type = self.false_type(src).clone_into_ast(src, dst);
            dst.ts_conditional_type(span, check_type, extends_type, true_type, false_type)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsInferType<SrcB> {
        type Cloned = TsInferType<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let type_parameter = self.type_parameter(src).clone_into_ast(src, dst);
            dst.ts_infer_type(span, type_parameter)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsTypeOperator<SrcB> {
        type Cloned = TsTypeOperator<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let operator = self.operator(src).clone_into_ast(src, dst);
            let type_annotation = self.type_annotation(src).clone_into_ast(src, dst);
            dst.ts_type_operator(span, operator, type_annotation)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsParenthesizedType<SrcB> {
        type Cloned = TsParenthesizedType<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let type_annotation = self.type_annotation(src).clone_into_ast(src, dst);
            dst.ts_parenthesized_type(span, type_annotation)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsFunctionType<SrcB> {
        type Cloned = TsFunctionType<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let type_parameters = self.type_parameters(src).clone_into_ast(src, dst);
            let this_param = self.this_param(src).clone_into_ast(src, dst);
            let params = self.params(src).clone_into_ast(src, dst);
            let return_type = self.return_type(src).clone_into_ast(src, dst);
            dst.ts_function_type(span, type_parameters, this_param, params, return_type)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsConstructorType<SrcB> {
        type Cloned = TsConstructorType<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let type_parameters = self.type_parameters(src).clone_into_ast(src, dst);
            let params = self.params(src).clone_into_ast(src, dst);
            let return_type = self.return_type(src).clone_into_ast(src, dst);
            let r#abstract = self.r#abstract(src).clone_into_ast(src, dst);
            dst.ts_constructor_type(span, type_parameters, params, return_type, r#abstract)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsTypePredicate<SrcB> {
        type Cloned = TsTypePredicate<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let parameter_name = self.parameter_name(src).clone_into_ast(src, dst);
            let type_annotation = self.type_annotation(src).clone_into_ast(src, dst);
            let asserts = self.asserts(src).clone_into_ast(src, dst);
            dst.ts_type_predicate(span, parameter_name, type_annotation, asserts)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsTypeLiteral<SrcB> {
        type Cloned = TsTypeLiteral<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let members = self.members(src).clone_into_ast(src, dst);
            dst.ts_type_literal(span, members)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsMappedType<SrcB> {
        type Cloned = TsMappedType<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let key = self.key(src).clone_into_ast(src, dst);
            let constraint = self.constraint(src).clone_into_ast(src, dst);
            let name_type = self.name_type(src).clone_into_ast(src, dst);
            let type_annotation = self.type_annotation(src).clone_into_ast(src, dst);
            let optional = self.optional(src).clone_into_ast(src, dst);
            let readonly = self.readonly(src).clone_into_ast(src, dst);
            dst.ts_mapped_type(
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
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsPropertySignature<SrcB> {
        type Cloned = TsPropertySignature<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let key = self.key(src).clone_into_ast(src, dst);
            let type_annotation = self.type_annotation(src).clone_into_ast(src, dst);
            let computed = self.computed(src).clone_into_ast(src, dst);
            let optional = self.optional(src).clone_into_ast(src, dst);
            let readonly = self.readonly(src).clone_into_ast(src, dst);
            dst.ts_property_signature(span, key, type_annotation, computed, optional, readonly)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsMethodSignature<SrcB> {
        type Cloned = TsMethodSignature<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let key = self.key(src).clone_into_ast(src, dst);
            let type_parameters = self.type_parameters(src).clone_into_ast(src, dst);
            let this_param = self.this_param(src).clone_into_ast(src, dst);
            let params = self.params(src).clone_into_ast(src, dst);
            let return_type = self.return_type(src).clone_into_ast(src, dst);
            let kind = self.kind(src).clone_into_ast(src, dst);
            let computed = self.computed(src).clone_into_ast(src, dst);
            let optional = self.optional(src).clone_into_ast(src, dst);
            dst.ts_method_signature(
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
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsCallSignatureDeclaration<SrcB> {
        type Cloned = TsCallSignatureDeclaration<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let type_parameters = self.type_parameters(src).clone_into_ast(src, dst);
            let this_param = self.this_param(src).clone_into_ast(src, dst);
            let params = self.params(src).clone_into_ast(src, dst);
            let return_type = self.return_type(src).clone_into_ast(src, dst);
            dst.ts_call_signature_declaration(
                span,
                type_parameters,
                this_param,
                params,
                return_type,
            )
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsConstructSignatureDeclaration<SrcB> {
        type Cloned = TsConstructSignatureDeclaration<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let type_parameters = self.type_parameters(src).clone_into_ast(src, dst);
            let params = self.params(src).clone_into_ast(src, dst);
            let return_type = self.return_type(src).clone_into_ast(src, dst);
            dst.ts_construct_signature_declaration(span, type_parameters, params, return_type)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsIndexSignature<SrcB> {
        type Cloned = TsIndexSignature<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let parameters = self.parameters(src).clone_into_ast(src, dst);
            let type_annotation = self.type_annotation(src).clone_into_ast(src, dst);
            let readonly = self.readonly(src).clone_into_ast(src, dst);
            let r#static = self.r#static(src).clone_into_ast(src, dst);
            dst.ts_index_signature(span, parameters, type_annotation, readonly, r#static)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsTypeAliasDeclaration<SrcB> {
        type Cloned = TsTypeAliasDeclaration<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let id = self.id(src).clone_into_ast(src, dst);
            let type_parameters = self.type_parameters(src).clone_into_ast(src, dst);
            let type_annotation = self.type_annotation(src).clone_into_ast(src, dst);
            let declare = self.declare(src).clone_into_ast(src, dst);
            dst.ts_type_alias_declaration(span, id, type_parameters, type_annotation, declare)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsInterfaceDeclaration<SrcB> {
        type Cloned = TsInterfaceDeclaration<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let id = self.id(src).clone_into_ast(src, dst);
            let type_parameters = self.type_parameters(src).clone_into_ast(src, dst);
            let extends = self.extends(src).clone_into_ast(src, dst);
            let body = self.body(src).clone_into_ast(src, dst);
            let declare = self.declare(src).clone_into_ast(src, dst);
            dst.ts_interface_declaration(span, id, type_parameters, extends, body, declare)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsInterfaceBody<SrcB> {
        type Cloned = TsInterfaceBody<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let body = self.body(src).clone_into_ast(src, dst);
            dst.ts_interface_body(span, body)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsInterfaceHeritage<SrcB> {
        type Cloned = TsInterfaceHeritage<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let expression = self.expression(src).clone_into_ast(src, dst);
            let type_arguments = self.type_arguments(src).clone_into_ast(src, dst);
            dst.ts_interface_heritage(span, expression, type_arguments)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsClassImplements<SrcB> {
        type Cloned = TsClassImplements<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let expression = self.expression(src).clone_into_ast(src, dst);
            let type_arguments = self.type_arguments(src).clone_into_ast(src, dst);
            dst.ts_class_implements(span, expression, type_arguments)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsEnumDeclaration<SrcB> {
        type Cloned = TsEnumDeclaration<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let id = self.id(src).clone_into_ast(src, dst);
            let body = self.body(src).clone_into_ast(src, dst);
            let is_const = self.is_const(src).clone_into_ast(src, dst);
            let declare = self.declare(src).clone_into_ast(src, dst);
            dst.ts_enum_declaration(span, id, body, is_const, declare)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsEnumBody<SrcB> {
        type Cloned = TsEnumBody<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let members = self.members(src).clone_into_ast(src, dst);
            dst.ts_enum_body(span, members)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsEnumMember<SrcB> {
        type Cloned = TsEnumMember<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let id = self.id(src).clone_into_ast(src, dst);
            let initializer = self.initializer(src).clone_into_ast(src, dst);
            let computed = self.computed(src).clone_into_ast(src, dst);
            dst.ts_enum_member(span, id, initializer, computed)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsModuleDeclaration<SrcB> {
        type Cloned = TsModuleDeclaration<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let id = self.id(src).clone_into_ast(src, dst);
            let attributes = self.attributes(src).clone_into_ast(src, dst);
            let body = self.body(src).clone_into_ast(src, dst);
            let kind = self.kind(src).clone_into_ast(src, dst);
            let declare = self.declare(src).clone_into_ast(src, dst);
            dst.ts_module_declaration(span, id, attributes, body, kind, declare)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsModuleBlock<SrcB> {
        type Cloned = TsModuleBlock<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let directives = self.directives(src).clone_into_ast(src, dst);
            let body = self.body(src).clone_into_ast(src, dst);
            dst.ts_module_block(span, directives, body)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsGlobalDeclaration<SrcB> {
        type Cloned = TsGlobalDeclaration<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let id = self.id(src).clone_into_ast(src, dst);
            let body = self.body(src).clone_into_ast(src, dst);
            let declare = self.declare(src).clone_into_ast(src, dst);
            dst.ts_global_declaration(span, id, body, declare)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsParameterProperty<SrcB> {
        type Cloned = TsParameterProperty<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let decorators = self.decorators(src).clone_into_ast(src, dst);
            let parameter = self.parameter(src).clone_into_ast(src, dst);
            let r#override = self.r#override(src).clone_into_ast(src, dst);
            let readonly = self.readonly(src).clone_into_ast(src, dst);
            let accessibility = self.accessibility(src).clone_into_ast(src, dst);
            dst.ts_parameter_property(
                span,
                decorators,
                parameter,
                r#override,
                readonly,
                accessibility,
            )
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsThisParameter<SrcB> {
        type Cloned = TsThisParameter<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let type_annotation = self.type_annotation(src).clone_into_ast(src, dst);
            dst.ts_this_parameter(span, type_annotation)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsAsExpression<SrcB> {
        type Cloned = TsAsExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let expression = self.expression(src).clone_into_ast(src, dst);
            let type_annotation = self.type_annotation(src).clone_into_ast(src, dst);
            dst.ts_as_expression(span, expression, type_annotation)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsSatisfiesExpression<SrcB> {
        type Cloned = TsSatisfiesExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let expression = self.expression(src).clone_into_ast(src, dst);
            let type_annotation = self.type_annotation(src).clone_into_ast(src, dst);
            dst.ts_satisfies_expression(span, expression, type_annotation)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsTypeAssertion<SrcB> {
        type Cloned = TsTypeAssertion<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let type_annotation = self.type_annotation(src).clone_into_ast(src, dst);
            let expression = self.expression(src).clone_into_ast(src, dst);
            dst.ts_type_assertion(span, type_annotation, expression)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsNonNullExpression<SrcB> {
        type Cloned = TsNonNullExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let expression = self.expression(src).clone_into_ast(src, dst);
            dst.ts_non_null_expression(span, expression)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsInstantiationExpression<SrcB> {
        type Cloned = TsInstantiationExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let expression = self.expression(src).clone_into_ast(src, dst);
            let type_arguments = self.type_arguments(src).clone_into_ast(src, dst);
            dst.ts_instantiation_expression(span, expression, type_arguments)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsExportAssignment<SrcB> {
        type Cloned = TsExportAssignment<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let expression = self.expression(src).clone_into_ast(src, dst);
            dst.ts_export_assignment(span, expression)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsNamespaceExportDeclaration<SrcB> {
        type Cloned = TsNamespaceExportDeclaration<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let id = self.id(src).clone_into_ast(src, dst);
            dst.ts_namespace_export_declaration(span, id)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsImportEqualsDeclaration<SrcB> {
        type Cloned = TsImportEqualsDeclaration<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let id = self.id(src).clone_into_ast(src, dst);
            let module_reference = self.module_reference(src).clone_into_ast(src, dst);
            let import_kind = self.import_kind(src).clone_into_ast(src, dst);
            dst.ts_import_equals_declaration(span, id, module_reference, import_kind)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsExternalModuleReference<SrcB> {
        type Cloned = TsExternalModuleReference<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let expression = self.expression(src).clone_into_ast(src, dst);
            dst.ts_external_module_reference(span, expression)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for TsIndexSignatureParameter<SrcB> {
        type Cloned = TsIndexSignatureParameter<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let name = self.name(src).clone_into_ast(src, dst);
            let type_annotation = self.type_annotation(src).clone_into_ast(src, dst);
            dst.ts_index_signature_parameter(span, name, type_annotation)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for JsxElementName<SrcB> {
        type Cloned = JsxElementName<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::JsxIdentifier => {
                    JsxElementName::JsxIdentifier(JsxIdentifier(self.0).clone_into_ast(src, dst))
                }
                NodeKind::JsxNamespacedName => JsxElementName::JsxNamespacedName(
                    JsxNamespacedName(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::JsxMemberExpression => JsxElementName::JsxMemberExpression(
                    JsxMemberExpression(self.0).clone_into_ast(src, dst),
                ),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for JsxMemberExpressionObject<SrcB> {
        type Cloned = JsxMemberExpressionObject<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::JsxIdentifier => JsxMemberExpressionObject::JsxIdentifier(
                    JsxIdentifier(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::JsxMemberExpression => JsxMemberExpressionObject::JsxMemberExpression(
                    JsxMemberExpression(self.0).clone_into_ast(src, dst),
                ),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for JsxAttributeName<SrcB> {
        type Cloned = JsxAttributeName<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::JsxIdentifier => {
                    JsxAttributeName::JsxIdentifier(JsxIdentifier(self.0).clone_into_ast(src, dst))
                }
                NodeKind::JsxNamespacedName => JsxAttributeName::JsxNamespacedName(
                    JsxNamespacedName(self.0).clone_into_ast(src, dst),
                ),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for JsxAttributeItem<SrcB> {
        type Cloned = JsxAttributeItem<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::JsxAttribute => {
                    JsxAttributeItem::JsxAttribute(JsxAttribute(self.0).clone_into_ast(src, dst))
                }
                NodeKind::JsxSpreadAttribute => JsxAttributeItem::JsxSpreadAttribute(
                    JsxSpreadAttribute(self.0).clone_into_ast(src, dst),
                ),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for JsxAttributeValue<SrcB> {
        type Cloned = JsxAttributeValue<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::StringLiteral => {
                    JsxAttributeValue::StringLiteral(StringLiteral(self.0).clone_into_ast(src, dst))
                }
                NodeKind::JsxExpressionContainer => JsxAttributeValue::JsxExpressionContainer(
                    JsxExpressionContainer(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::JsxElement => {
                    JsxAttributeValue::JsxElement(JsxElement(self.0).clone_into_ast(src, dst))
                }
                NodeKind::JsxFragment => {
                    JsxAttributeValue::JsxFragment(JsxFragment(self.0).clone_into_ast(src, dst))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for JsxExpression<SrcB> {
        type Cloned = JsxExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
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
                | NodeKind::JsxFragment => {
                    JsxExpression::Expr(Expr(self.0).clone_into_ast(src, dst))
                }
                NodeKind::JsxEmptyExpression => JsxExpression::JsxEmptyExpression(
                    JsxEmptyExpression(self.0).clone_into_ast(src, dst),
                ),
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for JsxChild<SrcB> {
        type Cloned = JsxChild<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let kind = unsafe { src.node_kind_unchecked(self.0) };
            match kind {
                NodeKind::JsxText => JsxChild::JsxText(JsxText(self.0).clone_into_ast(src, dst)),
                NodeKind::JsxExpressionContainer => JsxChild::JsxExpressionContainer(
                    JsxExpressionContainer(self.0).clone_into_ast(src, dst),
                ),
                NodeKind::JsxSpreadChild => {
                    JsxChild::JsxSpreadChild(JsxSpreadChild(self.0).clone_into_ast(src, dst))
                }
                NodeKind::JsxElement => {
                    JsxChild::JsxElement(JsxElement(self.0).clone_into_ast(src, dst))
                }
                NodeKind::JsxFragment => {
                    JsxChild::JsxFragment(JsxFragment(self.0).clone_into_ast(src, dst))
                }
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for JsxElement<SrcB> {
        type Cloned = JsxElement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let opening_element = self.opening_element(src).clone_into_ast(src, dst);
            let children = self.children(src).clone_into_ast(src, dst);
            let closing_element = self.closing_element(src).clone_into_ast(src, dst);
            dst.jsx_element(span, opening_element, children, closing_element)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for JsxOpeningElement<SrcB> {
        type Cloned = JsxOpeningElement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let name = self.name(src).clone_into_ast(src, dst);
            let type_arguments = self.type_arguments(src).clone_into_ast(src, dst);
            let attributes = self.attributes(src).clone_into_ast(src, dst);
            let self_closing = self.self_closing(src).clone_into_ast(src, dst);
            dst.jsx_opening_element(span, name, type_arguments, attributes, self_closing)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for JsxClosingElement<SrcB> {
        type Cloned = JsxClosingElement<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let name = self.name(src).clone_into_ast(src, dst);
            dst.jsx_closing_element(span, name)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for JsxFragment<SrcB> {
        type Cloned = JsxFragment<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let opening_fragment = self.opening_fragment(src).clone_into_ast(src, dst);
            let children = self.children(src).clone_into_ast(src, dst);
            let closing_fragment = self.closing_fragment(src).clone_into_ast(src, dst);
            dst.jsx_fragment(span, opening_fragment, children, closing_fragment)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for JsxOpeningFragment<SrcB> {
        type Cloned = JsxOpeningFragment<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            dst.jsx_opening_fragment(span)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for JsxClosingFragment<SrcB> {
        type Cloned = JsxClosingFragment<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            dst.jsx_closing_fragment(span)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for JsxIdentifier<SrcB> {
        type Cloned = JsxIdentifier<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let name = self.name(src).clone_into_ast(src, dst);
            dst.jsx_identifier(span, name)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for JsxNamespacedName<SrcB> {
        type Cloned = JsxNamespacedName<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let namespace = self.namespace(src).clone_into_ast(src, dst);
            let name = self.name(src).clone_into_ast(src, dst);
            dst.jsx_namespaced_name(span, namespace, name)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for JsxMemberExpression<SrcB> {
        type Cloned = JsxMemberExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let object = self.object(src).clone_into_ast(src, dst);
            let property = self.property(src).clone_into_ast(src, dst);
            dst.jsx_member_expression(span, object, property)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for JsxAttribute<SrcB> {
        type Cloned = JsxAttribute<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let name = self.name(src).clone_into_ast(src, dst);
            let value = self.value(src).clone_into_ast(src, dst);
            dst.jsx_attribute(span, name, value)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for JsxSpreadAttribute<SrcB> {
        type Cloned = JsxSpreadAttribute<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let argument = self.argument(src).clone_into_ast(src, dst);
            dst.jsx_spread_attribute(span, argument)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for JsxExpressionContainer<SrcB> {
        type Cloned = JsxExpressionContainer<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let expression = self.expression(src).clone_into_ast(src, dst);
            dst.jsx_expression_container(span, expression)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for JsxEmptyExpression<SrcB> {
        type Cloned = JsxEmptyExpression<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            dst.jsx_empty_expression(span)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for JsxText<SrcB> {
        type Cloned = JsxText<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let value = self.value(src).clone_into_ast(src, dst);
            dst.jsx_text(span, value)
        }
    }
    impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for JsxSpreadChild<SrcB> {
        type Cloned = JsxSpreadChild<DstB>;
        #[inline]
        fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
            let span = self.span(src).clone_into_ast(src, dst);
            let expression = self.expression(src).clone_into_ast(src, dst);
            dst.jsx_spread_child(span, expression)
        }
    }
}
