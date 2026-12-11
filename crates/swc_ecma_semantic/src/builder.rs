//! The semantic builder, a visitor that builds the semantic model and reports
//! the scope-dependent early errors the specification requires.

mod declarations;
mod js;
mod regex;
mod ts;

use std::{borrow::Cow, collections::hash_map::Entry};

use rustc_hash::FxHashMap;
use swc_next_allocator::Idx;
use swc_next_ecma_ast::{
    ArrayPattern, ArrowFunctionExpression, AssignmentExpression, AssignmentOperator,
    AssignmentPattern, Ast, BinaryOperator, BindingIdentifier, BindingProperty, BindingRestElement,
    BlockStatement, BooleanLiteral, CallExpression, CatchClause, Class, ClassBody, ClassType,
    Decorator, Diagnostic, Directive, ExportAllDeclaration, ExportDefaultDeclaration,
    ExportDefaultDeclarationKindData, ExportNamedDeclaration, ExportSpecifier, Expr,
    ForInStatement, ForOfStatement, ForStatement, FormalParameterItemData, FormalParameters,
    Function, FunctionBody, FunctionType, IdentifierName, IdentifierReference, IfStatement,
    ImportDeclaration, ImportOrExportKind, ImportSpecifier, JsxClosingElement, JsxIdentifier,
    JsxOpeningElement, JsxText, Label, MemberExpression, MethodDefinition, NodeId, NodeKind,
    NodeKindData, ObjectPattern, ParenthesizedExpression, PropertyDefinition, PropertyKey,
    PropertyKeyData, ScopeId, Severity, Span, StaticBlock, SwitchStatement, ThisExpression,
    TsArrayType, TsAsExpression, TsCallSignatureDeclaration, TsClassImplements, TsConditionalType,
    TsConstructSignatureDeclaration, TsConstructorType, TsEnumBody, TsEnumDeclaration,
    TsEnumMember, TsExportAssignment, TsFunction, TsFunctionType, TsGlobalDeclaration,
    TsImportEqualsDeclaration, TsImportType, TsIndexSignature, TsIndexedAccessType, TsInferType,
    TsInterfaceBody, TsInterfaceDeclaration, TsInterfaceHeritage, TsIntersectionType,
    TsJsDocNonNullableType, TsJsDocNullableType, TsJsDocUnknownType, TsLiteralType, TsMappedType,
    TsMethodDefinition, TsMethodSignature, TsModuleBlock, TsModuleDeclaration, TsModuleNameData,
    TsNamedTupleMember, TsNamespaceExportDeclaration, TsNonNullExpression, TsOptionalType,
    TsParenthesizedType, TsPropertySignature, TsQualifiedName, TsRestType, TsSatisfiesExpression,
    TsTemplateLiteralType, TsThisParameter, TsTupleType, TsType, TsTypeAliasDeclaration,
    TsTypeAnnotation, TsTypeAssertion, TsTypeLiteral, TsTypeOperator, TsTypeParameter,
    TsTypeParameterDeclaration, TsTypeParameterInstantiation, TsTypePredicate, TsTypeQuery,
    TsTypeReference, TsUnionType, UnaryExpression, UnaryOperator, UpdateExpression,
    VariableDeclaration, VariableKind, Visit, VisitWith, WithStatement,
};

use crate::{
    ReferenceFlags, ReferenceSpace, Semantic, SymbolFlags, SyntaxChecks,
    binder::{PreparedDeclaration, SymbolTracker},
    ecmascript,
    scope::{Scope, ScopeFlags, ScopeKind, ScopeTree},
};

pub struct SemanticBuilder<'traverse, 'a> {
    exported_names: FxHashMap<&'traverse [u8], NodeId>,
    export_specifiers: Vec<ExportSpecifier>,
    diagnostics: Vec<Diagnostic>,
    scope: ScopeTree<'a>,
    symbols: SymbolTracker<'a>,
    current_scope: ScopeId,
    // Type syntax and erased value expressions save and restore this default.
    default_reference_flags: ReferenceFlags,
    ts_namespace_depth: u32,
    reference_flags: ReferenceFlags,
    ast: &'traverse Ast<'a>,
    path: Vec<NodeId>,
    check_syntax: SyntaxChecks,
    in_ts_module_name: bool,
    annex_b_if_function: Option<NodeId>,
    catch_shared_body: Option<NodeId>,
    decorator_class_type: Option<ClassType>,
    current_export_named: Option<ExportNamedDeclaration>,
}

impl<'traverse, 'a> SemanticBuilder<'traverse, 'a> {
    pub fn new(ast: &'traverse Ast<'a>, check_syntax: SyntaxChecks) -> Self {
        let scope = ScopeTree::init(ast);
        let current_scope = ScopeId::from_usize(scope.list.len() - 1);
        let mut symbols = SymbolTracker::init(ast);
        for (id, scope) in scope.list.iter_enumerated() {
            symbols.record_scope(scope.node, id);
        }
        let path_capacity = if !check_syntax.is_empty() || ast.is_ts() {
            64
        } else {
            0
        };
        Self {
            exported_names: FxHashMap::default(),
            export_specifiers: Vec::new(),
            diagnostics: Vec::new(),
            scope,
            symbols,
            current_scope,
            default_reference_flags: ReferenceFlags::default(),
            ts_namespace_depth: 0,
            reference_flags: ReferenceFlags::default(),
            ast,
            path: Vec::with_capacity(path_capacity),
            check_syntax,
            in_ts_module_name: false,
            annex_b_if_function: None,
            catch_shared_body: None,
            decorator_class_type: None,
            current_export_named: None,
        }
    }

    pub fn visit_program(&mut self) {
        let root = self.ast.root_program();
        match (!self.check_syntax.is_empty(), self.ast.is_ts()) {
            (true, true) => root.visit_with(&mut BuilderVisitor::<true, true>(self)),
            (true, false) => root.visit_with(&mut BuilderVisitor::<true, false>(self)),
            (false, true) => root.visit_with(&mut BuilderVisitor::<false, true>(self)),
            (false, false) => root.visit_with(&mut BuilderVisitor::<false, false>(self)),
        }
    }

    pub fn build(mut self) -> (Semantic<'a>, Vec<Diagnostic>) {
        self.finish();
        (
            self.symbols.finalize(self.ast, self.scope),
            self.diagnostics,
        )
    }

    pub fn into_diagnostics(mut self) -> Vec<Diagnostic> {
        self.finish();
        self.diagnostics
    }

    fn finish(&mut self) {
        let check_syntax = self.check_syntax;
        self.symbols.bind_annex_b_functions(self.ast, &self.scope);
        let (export_alias_issues, import_alias_issues) =
            self.symbols
                .resolve_ts_aliases(self.ast, &self.scope, check_syntax);
        if check_syntax.ts_aliases() {
            ts::check_ts_alias_issues(self, export_alias_issues, import_alias_issues);
        }
        debug_assert!(self.path.is_empty());
    }

    fn parent(&self) -> Option<NodeId> {
        self.path.iter().rev().nth(1).copied()
    }

    fn current_node(&self) -> Option<NodeId> {
        self.path.last().copied()
    }

    fn ancestors(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.path.iter().rev().copied()
    }

    #[inline]
    fn record_identifier_reference(&mut self, node: IdentifierReference, flags: ReferenceFlags) {
        self.symbols
            .add_identifier_reference(self.ast, node, self.current_scope, flags);
    }

    /// Type syntax uses type defaults; erased computed keys use expression defaults.
    fn in_type_position(&self) -> bool {
        self.default_reference_flags.space == ReferenceSpace::Type
    }

    /// True when the walker is currently inside a TS namespace body.
    fn in_ts_namespace(&self) -> bool {
        self.ts_namespace_depth > 0
    }

    #[inline]
    fn replace_reference_flags(&mut self, flags: ReferenceFlags) -> ReferenceFlags {
        std::mem::replace(&mut self.reference_flags, flags)
    }

    #[inline]
    fn replace_default_reference_flags(&mut self, flags: ReferenceFlags) -> ReferenceFlags {
        std::mem::replace(&mut self.default_reference_flags, flags)
    }

    #[inline]
    fn enter_type_position(&mut self) -> ReferenceFlags {
        let flags = ReferenceFlags::default()
            .with_space(ReferenceSpace::Type)
            .no_access();
        std::mem::replace(&mut self.default_reference_flags, flags)
    }

    #[inline]
    fn exit_type_position(&mut self, previous: ReferenceFlags) {
        debug_assert!(self.in_type_position());
        self.default_reference_flags = previous;
        self.reference_flags = previous;
    }

    #[inline]
    fn assignment_reference_flags(&self, read: bool) -> ReferenceFlags {
        let flags = self.default_reference_flags;
        if !flags.is_read() {
            flags
        } else if read {
            flags.read_write()
        } else {
            flags.write_only()
        }
    }

    #[inline]
    fn flags_with_space(&self, space: ReferenceSpace) -> ReferenceFlags {
        let flags = self.default_reference_flags.with_space(space);
        if space.in_type_position() {
            flags.no_access()
        } else {
            flags
        }
    }

    #[inline]
    fn push_scope(&mut self, kind: ScopeKind, node: NodeId, flags: ScopeFlags) {
        self.current_scope = self.scope.push_scope(self.current_scope, kind, node, flags);
        self.symbols.record_scope(node, self.current_scope);
    }

    #[inline]
    fn pop_scope(&mut self) {
        // Root and its source-type wrapper are never popped directly by the ordinary walk.
        self.current_scope = self
            .current_scope()
            .parent
            .expect("non-root scopes have a parent");
    }

    // Ordinary functions own arguments whether or not they have a body.
    // Arrows, function types and interface signatures use other scope entries.
    #[inline]
    fn push_function_scope(&mut self, node: NodeId, flags: ScopeFlags) {
        self.push_scope(
            ScopeKind::Function,
            node,
            ScopeFlags {
                arguments_barrier: true,
                ..flags
            },
        );
    }

    fn enter_ts_lookup_view(&mut self, node: NodeId, kind: ScopeKind) {
        debug_assert!(kind.is_ts_lookup_view());
        self.push_scope(kind, node, self.inherit_strict_flag());
    }

    fn exit_ts_lookup_view(&mut self, node: NodeId) {
        debug_assert_eq!(self.current_scope().node, node);
        debug_assert!(self.current_scope().kind.is_ts_lookup_view());
        self.pop_scope();
    }

    // A node owns its lexical scopes.
    // Lookup views have a separate lifetime: their root node may
    // create lexical scopes without owning the surrounding lookup view.
    #[inline]
    fn exit_scope(&mut self, node: NodeId) {
        while self.current_scope.index() != 0
            && self.current_scope().node == node
            && !self.current_scope().kind.is_ts_lookup_view()
        {
            self.pop_scope();
        }
    }

    /// The current scope.
    #[inline]
    fn current_scope(&self) -> Scope {
        self.scope.get(self.current_scope)
    }

    #[inline]
    // Mutable view used while collecting strict-mode flags.
    fn current_scope_mut(&mut self) -> &mut Scope {
        &mut self.scope.list[self.current_scope]
    }

    /// Whether the current scope is in strict mode.
    #[inline]
    fn is_strict(&self) -> bool {
        self.current_scope().flags.strict
    }

    #[inline]
    fn inherit_strict_flag(&self) -> ScopeFlags {
        ScopeFlags {
            strict: self.current_scope().flags.strict,
            ..ScopeFlags::default()
        }
    }

    // "use strict" applies retroactively to the whole function including
    // its parameter list, so peek into the body and set the flag at
    // scope-creation time, before any parameter is visited
    #[inline]
    fn has_retroactive_use_strict(&self, body: FunctionBody) -> bool {
        let tree = self.ast;
        let directives = body.directives(tree);
        if directives.is_empty() {
            return false;
        }
        for directive in directives.iter() {
            let directive = tree.get_node_in_sub_range(directive);
            if tree.get_utf8(directive.value(tree)) == "use strict" {
                return true;
            }
        }
        false
    }

    #[inline(always)]
    fn check(&mut self, node_data: NodeKindData) {
        match node_data {
            NodeKindData::Program(_) => js::check_program(self),
            NodeKindData::StringLiteral(node) => js::check_string_literal(self, node),
            NodeKindData::NumericLiteral(node) => js::check_numeric_literal(self, node),
            NodeKindData::RegExpLiteral(node) => js::check_reg_exp_literal(self, node),
            NodeKindData::IdentifierReference(node) => {
                let tree = self.ast;
                let name = tree.get_utf8(node.name(tree)).as_bytes();
                js::check_identifier_reference(self, node, name);
                if tree.is_ts() && name == b"await" {
                    ts::check_contextual_await(
                        self,
                        node.node_id(),
                        "'await' cannot be used as an identifier here",
                    );
                }
            }
            NodeKindData::LabelIdentifier(node) => js::check_label_identifier(self, node),
            NodeKindData::BinaryExpression(node) => js::check_binary_expression(self, node),
            NodeKindData::UnaryExpression(node) => js::check_unary_expression(self, node),
            NodeKindData::UpdateExpression(node) => js::check_update_expression(self, node),
            NodeKindData::AssignmentExpression(node) => js::check_assignment_expression(self, node),
            NodeKindData::VariableDeclaration(node) => js::check_variable_declaration(self, node),
            NodeKindData::SwitchStatement(node) => js::check_switch_statement(self, node),
            NodeKindData::ForInStatement(node) => js::check_for_in_statement(self, node),
            NodeKindData::ForOfStatement(node) => js::check_for_of_statement(self, node),
            NodeKindData::BreakStatement(node) => js::check_break_statement(self, node),
            NodeKindData::ContinueStatement(node) => js::check_continue_statement(self, node),
            NodeKindData::LabeledStatement(node) => {
                js::check_labeled_statement(self, node);
                ts::check_labeled_statement(self, node);
            }
            NodeKindData::Directive(node) => js::check_directive(self, node),
            NodeKindData::ClassBody(node) => js::check_class_body(self, node),
            NodeKindData::MethodDefinition(node) => ts::check_method_definition(self, node),
            NodeKindData::Function(node) => js::check_function(self, node),
            NodeKindData::WithStatement(node) => js::check_with_statement(self, node),
            NodeKindData::ObjectExpression(node) => js::check_object_expression(self, node),
            NodeKindData::MemberExpression(node) => js::check_member_expression(self, node),
            NodeKindData::CallExpression(node) => js::check_call_expression(self, node),
            NodeKindData::AwaitExpression(node) => js::check_await_expression(self, node),
            NodeKindData::YieldExpression(node) => js::check_yield_expression(self, node),
            NodeKindData::TsParameterProperty(node) => ts::check_parameter_property(self, node),
            NodeKindData::ImportDeclaration(node) => js::check_import_declaration(self, node),
            NodeKindData::ExportNamedDeclaration(node) => {
                js::check_export_named_declaration(self, node)
            }
            NodeKindData::ExportDefaultDeclaration(node) => {
                js::check_export_default_declaration(self, node)
            }
            NodeKindData::TsExportAssignment(node) => ts::check_ts_export_assignment(self, node),
            NodeKindData::TsModuleDeclaration(node) => ts::check_ts_module_declaration(self, node),
            NodeKindData::TsGlobalDeclaration(node) => ts::check_ts_global_declaration(self, node),
            NodeKindData::ExportAllDeclaration(node) => {
                js::check_export_all_declaration(self, node)
            }
            NodeKindData::ExportSpecifier(node) => js::check_export_specifier(self, node),
            _ => {}
        }
    }

    fn report_unresolved_export(&mut self, tree: &Ast<'a>, name: &[u8], node: NodeId) {
        let message = self.unresolved_export_message(name);
        self.report(tree.span(node), message, ReportOptions::default());
    }

    fn report_non_local_export(&mut self, tree: &Ast<'a>, name: &[u8], node: NodeId) {
        let message = self.fmt(format_args!(
            "Cannot export '{}'. Only local declarations can be exported from a module",
            String::from_utf8_lossy(name)
        ));
        self.report(tree.span(node), message, ReportOptions::default());
    }

    fn unresolved_export_message(&self, name: &[u8]) -> String {
        self.fmt(format_args!(
            "Export '{}' is not defined",
            String::from_utf8_lossy(name)
        ))
    }

    #[cold]
    fn report_redeclaration(
        &mut self,
        tree: &Ast<'a>,
        name: &[u8],
        node: NodeId,
        existing_node: NodeId,
        existing_flags: SymbolFlags,
    ) {
        let name = String::from_utf8_lossy(name);
        let current_span = tree.span(node);
        let existing_span = tree.span(existing_node);
        let kind = existing_flags.diagnostic_kind();
        let article = if matches!(kind.as_bytes()[0], b'a' | b'e' | b'i' | b'o' | b'u') {
            "an"
        } else {
            "a"
        };
        let name = name.as_ref();
        let message = ["Identifier '", name, "' has already been declared"].concat();
        let first = [
            "'",
            name,
            "' was first declared as ",
            article,
            " ",
            kind,
            " here",
        ]
        .concat();
        let help = [
            "Consider removing or renaming this declaration of '",
            name,
            "'",
        ]
        .concat();
        self.report(
            current_span,
            message,
            ReportOptions {
                help: Some(Cow::Owned(help)),
                labels: vec![
                    self.label(existing_span, first),
                    self.label(current_span, "cannot be redeclared here"),
                ],
                ..ReportOptions::default()
            },
        );
    }

    #[cold]
    fn report(
        &mut self,
        span: Span,
        message: impl Into<Cow<'static, str>>,
        options: ReportOptions,
    ) {
        let message = message.into();
        debug_assert!(span.start <= span.end);
        debug_assert!(!message.is_empty());
        self.diagnostics.push(Diagnostic {
            severity: options.severity,
            message,
            span,
            help: options.help,
            labels: options.labels,
        });
    }

    fn label(&self, span: Span, message: impl Into<Cow<'static, str>>) -> Label {
        Label {
            span,
            message: message.into(),
        }
    }

    fn labels(&self, items: &[Label]) -> Vec<Label> {
        items.to_vec()
    }

    fn fmt(&self, arguments: std::fmt::Arguments<'_>) -> String {
        arguments.to_string()
    }
}

#[repr(transparent)]
struct BuilderVisitor<'b, 'traverse, 'a, const CHECK_SYNTAX: bool, const IS_TS: bool>(
    &'b mut SemanticBuilder<'traverse, 'a>,
);

impl<'traverse, 'a, const CHECK_SYNTAX: bool, const IS_TS: bool> std::ops::Deref
    for BuilderVisitor<'_, 'traverse, 'a, CHECK_SYNTAX, IS_TS>
{
    type Target = SemanticBuilder<'traverse, 'a>;

    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        self.0
    }
}

impl<'traverse, 'a, const CHECK_SYNTAX: bool, const IS_TS: bool> std::ops::DerefMut
    for BuilderVisitor<'_, 'traverse, 'a, CHECK_SYNTAX, IS_TS>
{
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.0
    }
}

impl<'traverse, 'a, const CHECK_SYNTAX: bool, const IS_TS: bool>
    BuilderVisitor<'_, 'traverse, 'a, CHECK_SYNTAX, IS_TS>
{
    const TRACK_PATH: bool = CHECK_SYNTAX || IS_TS;

    #[inline(always)]
    fn take_reference_flags(&mut self) -> ReferenceFlags {
        let flags = self.reference_flags;
        self.reference_flags = if IS_TS {
            self.default_reference_flags
        } else {
            ReferenceFlags::default()
        };
        flags
    }

    #[inline(always)]
    fn enter_node(&mut self, node: NodeId) -> ReferenceFlags {
        if Self::TRACK_PATH {
            self.path.push(node);
        }
        self.take_reference_flags()
    }

    #[inline]
    fn visit_with_reference_flags<T>(&mut self, node: T, flags: ReferenceFlags)
    where
        T: VisitWith<'a, Self>,
    {
        let previous = self.replace_reference_flags(flags);
        node.visit_with(self);
        self.replace_reference_flags(previous);
    }

    #[inline]
    fn visit_with_reference_context<T>(&mut self, node: T, flags: ReferenceFlags)
    where
        T: VisitWith<'a, Self>,
    {
        let previous = self.replace_default_reference_flags(flags);
        self.visit_with_reference_flags(node, flags);
        self.replace_default_reference_flags(previous);
    }

    fn visit_assertion_type(&mut self, annotation: TsType) {
        let tree = self.ast;
        if let NodeKindData::TsTypeReference(reference) = tree.kind_data(annotation.node_id())
            && reference.type_arguments(tree).is_none()
            && let NodeKindData::IdentifierReference(name) =
                tree.kind_data(reference.type_name(tree).node_id())
            && tree.get_utf8(name.name(tree)) == "const"
        {
            // Like TS7's isConstTypeReferenceName, this applies only to the
            // bare marker in an assertion, never to an ordinary type name.
            return;
        }
        annotation.visit_with(self);
    }

    #[inline]
    fn visit_type_member_key(&mut self, key: PropertyKey, computed: bool) {
        if computed {
            // TypeScript checks computed names as expressions in value space,
            // even on erased declarations. Apply that context to the whole key.
            let flags = self.flags_with_space(ReferenceSpace::Typeof);
            self.visit_with_reference_context(key, flags);
        } else {
            key.visit_with(self);
        }
    }

    #[inline]
    fn visit_erased_member_key(&mut self, key: PropertyKey, computed: bool, decorated: bool) {
        if decorated {
            // Legacy decorators evaluate a computed key even when the member
            // declaration itself is erased.
            key.visit_with(self);
        } else {
            self.visit_type_member_key(key, computed);
        }
    }

    fn visit_ts_heritage_expression(
        &mut self,
        expression: Expr,
        type_arguments: Option<TsTypeParameterInstantiation>,
    ) {
        let space = if self.ast.node_kind(expression.node_id()) == NodeKind::MemberExpression {
            ReferenceSpace::Namespace
        } else {
            ReferenceSpace::Type
        };
        let flags = self.flags_with_space(space);
        self.visit_with_reference_flags(expression, flags);
        type_arguments.visit_with(self);
    }

    fn visit_js_reference_target<T>(&mut self, node: T, node_id: NodeId, flags: ReferenceFlags)
    where
        T: VisitWith<'a, Self>,
    {
        let tree = self.ast;
        match tree.kind_data(node_id) {
            NodeKindData::IdentifierReference(ident) => {
                let builder = &mut *self.0;
                builder.symbols.add_js_identifier_reference(
                    builder.ast,
                    ident,
                    builder.current_scope,
                    flags,
                );
            }
            NodeKindData::ParenthesizedExpression(paren) => {
                let expr = paren.expression(tree);
                self.visit_js_reference_target(expr, expr.node_id(), flags);
            }
            NodeKindData::MemberExpression(member) => {
                member.object(tree).visit_with(self);
                if member.computed(tree) {
                    member.property(tree).visit_with(self);
                }
            }
            NodeKindData::AssignmentPattern(pat) => {
                let left = pat.left(tree);
                self.visit_js_reference_target(left, left.node_id(), flags);
                pat.right(tree).visit_with(self);
            }
            NodeKindData::BindingRestElement(rest) => {
                let arg = rest.argument(tree);
                self.visit_js_reference_target(arg, arg.node_id(), flags);
            }
            NodeKindData::ArrayPattern(array) => {
                for element in array.elements(tree).iter() {
                    if let Some(element) = tree.get_node_in_sub_range(element) {
                        self.visit_js_reference_target(element, element.node_id(), flags);
                    }
                }
                if let Some(rest) = array.rest(tree) {
                    self.visit_js_reference_target(rest, rest.node_id(), flags);
                }
            }
            NodeKindData::ObjectPattern(object) => {
                for property in object.properties(tree).iter() {
                    let property = tree.get_node_in_sub_range(property);
                    if property.computed(tree) {
                        property.key(tree).visit_with(self);
                    }
                    let val = property.value(tree);
                    self.visit_js_reference_target(val, val.node_id(), flags);
                }
                if let Some(rest) = object.rest(tree) {
                    self.visit_js_reference_target(rest, rest.node_id(), flags);
                }
            }
            NodeKindData::BindingProperty(property) => {
                if property.computed(tree) {
                    property.key(tree).visit_with(self);
                }
                let val = property.value(tree);
                self.visit_js_reference_target(val, val.node_id(), flags);
            }
            _ => node.visit_with(self),
        }
    }

    #[inline]
    fn visit_js_formal_parameters(&mut self, node: FormalParameters) -> bool {
        let tree = self.ast;
        let items = node.items(tree);
        let rest = node.rest(tree);
        if items.is_empty() && rest.is_none() {
            self.symbols.export_state = Default::default();
            return false;
        }
        let current = self.current_scope;
        let saved = self.symbols.enter_formal_parameters(current);
        let mut has_param_expr = false;
        for item in items.iter() {
            let item = tree.get_node_in_sub_range(item);
            let parameter = match tree.formal_parameter_item_data(item) {
                FormalParameterItemData::FormalParameter(parameter) => parameter,
                FormalParameterItemData::TsParameterProperty(property) => property.parameter(tree),
            };
            let decorators = parameter.decorators(tree);
            if !decorators.is_empty() {
                decorators.visit_with(self);
            }
            let pattern = parameter.pattern(tree);
            if let NodeKindData::BindingIdentifier(ident) = tree.kind_data(pattern.node_id()) {
                let builder = &mut *self.0;
                builder.symbols.declare_js_binding_identifier(
                    builder.ast,
                    ident,
                    &builder.scope,
                    builder.current_scope,
                );
            } else {
                pattern.visit_with(self);
                if !has_param_expr
                    && ecmascript::find_pattern_expression(tree, Some(pattern.node_id())).is_some()
                {
                    has_param_expr = true;
                }
            }
            if let Some(initializer) = parameter.initializer(tree) {
                has_param_expr = true;
                initializer.visit_with(self);
            }
        }
        if let Some(rest) = rest {
            rest.visit_with(self);
            if !has_param_expr
                && ecmascript::find_pattern_expression(tree, Some(rest.argument(tree).node_id()))
                    .is_some()
            {
                has_param_expr = true;
            }
        }
        self.symbols.exit_formal_parameters(saved);
        has_param_expr
    }

    fn visit_function_body_with_params(&mut self, node: FunctionBody, has_param_expr: bool) {
        let saved_scope = self.current_scope;
        if has_param_expr {
            let function = self.current_scope;
            let flags = self.inherit_strict_flag();
            self.push_scope(ScopeKind::FunctionBody, node.node_id(), flags);
            let body_scope = self.current_scope;
            self.scope.list[function].function_body = Some(body_scope);
        }
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        if has_param_expr {
            let current = self.current_scope;
            self.0.symbols.link_parameter_vars(&self.0.scope, current);
            self.current_scope = saved_scope;
        }
        self.leave_node(NodeKindData::FunctionBody(node));
    }
}

impl<'a, const CHECK_SYNTAX: bool, const IS_TS: bool> Visit<'a>
    for BuilderVisitor<'_, '_, 'a, CHECK_SYNTAX, IS_TS>
{
    const VISIT_TS_TYPES: bool = IS_TS;

    #[inline(always)]
    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    #[inline(always)]
    fn enter_node(&mut self, node: NodeKindData) {
        if Self::TRACK_PATH {
            self.path.push(node.node_id());
            self.reference_flags = self.default_reference_flags;
        }
    }

    #[inline(always)]
    fn leave_node(&mut self, node: NodeKindData) {
        if CHECK_SYNTAX {
            self.check(node);
        }
        if Self::TRACK_PATH {
            let current = self.path.pop();
            debug_assert_eq!(current, Some(node.node_id()));
        }
    }

    #[inline]
    fn visit_update_expression(&mut self, node: UpdateExpression) {
        if !CHECK_SYNTAX && !IS_TS {
            let argument = node.argument(self.ast);
            self.visit_js_reference_target(
                argument,
                argument.node_id(),
                ReferenceFlags::default().read_write(),
            );
            return;
        }
        self.enter_node(node.node_id());
        let argument = node.argument(self.ast);
        let flags = self.assignment_reference_flags(true);
        self.visit_with_reference_flags(argument, flags);
        self.leave_node(NodeKindData::UpdateExpression(node));
    }

    #[inline]
    fn visit_assignment_expression(&mut self, node: AssignmentExpression) {
        if !CHECK_SYNTAX && !IS_TS {
            let tree = self.ast;
            let left = node.left(tree);
            let flags = if node.operator(tree) != AssignmentOperator::Assign {
                ReferenceFlags::default().read_write()
            } else {
                ReferenceFlags::default().write_only()
            };
            self.visit_js_reference_target(left, left.node_id(), flags);
            node.right(tree).visit_with(self);
            return;
        }
        self.enter_node(node.node_id());
        if IS_TS {
            let builder = &mut *self.0;
            builder.symbols.record_ts_expando_assignment(
                builder.ast,
                node,
                &builder.scope,
                builder.current_scope,
                builder.path.iter().rev().copied(),
            );
        }
        let left = node.left(self.ast);
        let read = node.operator(self.ast) != AssignmentOperator::Assign;
        let flags = self.assignment_reference_flags(read);
        self.visit_with_reference_flags(left, flags);
        node.right(self.ast).visit_with(self);
        self.leave_node(NodeKindData::AssignmentExpression(node));
    }

    #[inline]
    fn visit_member_expression(&mut self, node: MemberExpression) {
        if !CHECK_SYNTAX && !IS_TS {
            let tree = self.ast;
            node.object(tree).visit_with(self);
            if node.computed(tree) {
                node.property(tree).visit_with(self);
            }
            return;
        }
        let node_flags = self.enter_node(node.node_id());
        // Assignment writes the property, not its base. Both the base and a
        // computed property are evaluated as reads.
        let object_flags = self.flags_with_space(node_flags.space);
        self.visit_with_reference_flags(node.object(self.ast), object_flags);
        if CHECK_SYNTAX || node.computed(self.ast) {
            node.property(self.ast).visit_with(self);
        }
        self.leave_node(NodeKindData::MemberExpression(node));
    }

    #[inline]
    fn visit_object_property(&mut self, node: swc_next_ecma_ast::ObjectProperty) {
        if !CHECK_SYNTAX && !IS_TS {
            let tree = self.ast;
            if node.computed(tree) {
                node.key(tree).visit_with(self);
            }
            node.value(tree).visit_with(self);
            return;
        }
        self.enter_node(node.node_id());
        let tree = self.ast;
        if CHECK_SYNTAX || node.computed(tree) {
            node.key(tree).visit_with(self);
        }
        node.value(tree).visit_with(self);
        self.leave_node(NodeKindData::ObjectProperty(node));
    }

    #[inline]
    fn visit_method_definition(&mut self, node: MethodDefinition) {
        if !CHECK_SYNTAX && !IS_TS {
            let tree = self.ast;
            node.decorators(tree).visit_with(self);
            if node.computed(tree) {
                node.key(tree).visit_with(self);
            }
            node.value(tree).visit_with(self);
            return;
        }
        self.enter_node(node.node_id());
        let tree = self.ast;
        node.decorators(tree).visit_with(self);
        if CHECK_SYNTAX || node.computed(tree) {
            node.key(tree).visit_with(self);
        }
        node.value(tree).visit_with(self);
        self.leave_node(NodeKindData::MethodDefinition(node));
    }

    #[inline]
    fn visit_parenthesized_expression(&mut self, node: ParenthesizedExpression) {
        if !CHECK_SYNTAX && !IS_TS {
            node.expression(self.ast).visit_with(self);
            return;
        }
        let node_flags = self.enter_node(node.node_id());
        self.visit_with_reference_flags(node.expression(self.ast), node_flags);
        self.leave_node(NodeKindData::ParenthesizedExpression(node));
    }

    #[inline]
    fn visit_ts_as_expression(&mut self, node: TsAsExpression) {
        let node_flags = self.enter_node(node.node_id());
        self.visit_with_reference_flags(node.expression(self.ast), node_flags);
        self.visit_assertion_type(node.type_annotation(self.ast));
        self.leave_node(NodeKindData::TsAsExpression(node));
    }

    #[inline]
    fn visit_ts_satisfies_expression(&mut self, node: TsSatisfiesExpression) {
        let node_flags = self.enter_node(node.node_id());
        self.visit_with_reference_flags(node.expression(self.ast), node_flags);
        node.type_annotation(self.ast).visit_with(self);
        self.leave_node(NodeKindData::TsSatisfiesExpression(node));
    }

    #[inline]
    fn visit_ts_type_assertion(&mut self, node: TsTypeAssertion) {
        let node_flags = self.enter_node(node.node_id());
        self.visit_assertion_type(node.type_annotation(self.ast));
        self.visit_with_reference_flags(node.expression(self.ast), node_flags);
        self.leave_node(NodeKindData::TsTypeAssertion(node));
    }

    #[inline]
    fn visit_ts_non_null_expression(&mut self, node: TsNonNullExpression) {
        let node_flags = self.enter_node(node.node_id());
        self.visit_with_reference_flags(node.expression(self.ast), node_flags);
        self.leave_node(NodeKindData::TsNonNullExpression(node));
    }

    #[inline]
    fn visit_unary_expression(&mut self, node: UnaryExpression) {
        if !CHECK_SYNTAX && !IS_TS {
            let tree = self.ast;
            let argument = node.argument(tree);
            if node.operator(tree) == UnaryOperator::Delete {
                self.visit_js_reference_target(
                    argument,
                    argument.node_id(),
                    ReferenceFlags::default().no_access(),
                );
            } else {
                argument.visit_with(self);
            }
            return;
        }
        self.enter_node(node.node_id());
        let argument = node.argument(self.ast);
        if node.operator(self.ast) == UnaryOperator::Delete {
            let flags = self.default_reference_flags.no_access();
            self.visit_with_reference_flags(argument, flags);
        } else {
            argument.visit_with(self);
        }
        self.leave_node(NodeKindData::UnaryExpression(node));
    }

    // These leaves have neither binding actions nor syntax checks. Consume
    // pending reference flags without adding an unused ancestry entry.
    #[inline(always)]
    fn visit_this_expression(&mut self, _node: ThisExpression) {
        if CHECK_SYNTAX || IS_TS {
            self.take_reference_flags();
        }
    }

    #[inline(always)]
    fn visit_boolean_literal(&mut self, _node: BooleanLiteral) {
        if CHECK_SYNTAX || IS_TS {
            self.take_reference_flags();
        }
    }

    #[inline(always)]
    fn visit_identifier_name(&mut self, _node: IdentifierName) {
        if CHECK_SYNTAX || IS_TS {
            self.take_reference_flags();
        }
    }

    #[inline(always)]
    fn visit_string_literal(&mut self, node: swc_next_ecma_ast::StringLiteral) {
        if CHECK_SYNTAX {
            self.enter_node(node.node_id());
            self.leave_node(NodeKindData::StringLiteral(node));
        }
    }

    #[inline(always)]
    fn visit_numeric_literal(&mut self, node: swc_next_ecma_ast::NumericLiteral) {
        if CHECK_SYNTAX {
            self.enter_node(node.node_id());
            self.leave_node(NodeKindData::NumericLiteral(node));
        }
    }

    #[inline(always)]
    fn visit_null_literal(&mut self, _node: swc_next_ecma_ast::NullLiteral) {}

    #[inline(always)]
    fn visit_big_int_literal(&mut self, _node: swc_next_ecma_ast::BigIntLiteral) {}

    #[inline(always)]
    fn visit_reg_exp_literal(&mut self, node: swc_next_ecma_ast::RegExpLiteral) {
        if CHECK_SYNTAX {
            self.enter_node(node.node_id());
            self.leave_node(NodeKindData::RegExpLiteral(node));
        }
    }

    #[inline(always)]
    fn visit_template_element(&mut self, _node: swc_next_ecma_ast::TemplateElement) {}

    #[inline(always)]
    fn visit_private_identifier(&mut self, _node: swc_next_ecma_ast::PrivateIdentifier) {}

    #[inline(always)]
    fn visit_label_identifier(&mut self, node: swc_next_ecma_ast::LabelIdentifier) {
        if CHECK_SYNTAX {
            self.enter_node(node.node_id());
            self.leave_node(NodeKindData::LabelIdentifier(node));
        }
    }

    #[inline(always)]
    fn visit_super(&mut self, _node: swc_next_ecma_ast::Super) {}

    #[inline(always)]
    fn visit_empty_statement(&mut self, _node: swc_next_ecma_ast::EmptyStatement) {}

    #[inline(always)]
    fn visit_debugger_statement(&mut self, _node: swc_next_ecma_ast::DebuggerStatement) {}

    #[inline]
    fn visit_identifier_reference(&mut self, node: IdentifierReference) {
        // This leaf has no children. Only syntax checks inspect its ancestry;
        // binding still consumes the pending reference flags in either mode.
        if !CHECK_SYNTAX && !IS_TS {
            let builder = &mut *self.0;
            builder.symbols.add_js_identifier_reference(
                builder.ast,
                node,
                builder.current_scope,
                ReferenceFlags::default(),
            );
            return;
        }
        if CHECK_SYNTAX && self.check_syntax.identifier_references() {
            let flags = self.enter_node(node.node_id());
            self.record_identifier_reference(node, flags);
            self.check(NodeKindData::IdentifierReference(node));
            let current = self.path.pop();
            debug_assert_eq!(current, Some(node.node_id()));
        } else {
            let flags = self.take_reference_flags();
            self.record_identifier_reference(node, flags);
        }
    }

    #[inline]
    fn visit_binding_identifier(&mut self, node: BindingIdentifier) {
        if !CHECK_SYNTAX && !IS_TS {
            let builder = &mut *self.0;
            builder.symbols.declare_js_binding_identifier(
                builder.ast,
                node,
                &builder.scope,
                builder.current_scope,
            );
            return;
        }
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        let prepared = if CHECK_SYNTAX && self.check_syntax.binding_identifiers() {
            let tree = self.ast;
            let name = tree.get_utf8(node.name(tree)).as_bytes();
            let prepared = js::check_binding_identifier(self.0, node, name);
            if tree.is_ts() && name == b"await" {
                ts::check_contextual_await(
                    self.0,
                    node.node_id(),
                    "'await' cannot be used as a binding identifier here",
                );
            }
            prepared
        } else {
            None
        };
        if Self::TRACK_PATH {
            let current = self.path.pop();
            debug_assert_eq!(current, Some(node.node_id()));
        }
        let builder = &mut *self.0;
        if let Some(prepared) = prepared {
            builder.symbols.declare_prepared_binding_identifier(
                builder.ast,
                node,
                &builder.scope,
                builder.current_scope,
                prepared,
            );
        } else {
            builder.symbols.declare_binding_identifier(
                builder.ast,
                node,
                &builder.scope,
                builder.current_scope,
            );
        }
    }

    #[inline]
    fn visit_assignment_pattern(&mut self, node: AssignmentPattern) {
        if !CHECK_SYNTAX && !IS_TS {
            node.left(self.ast).visit_with(self);
            node.right(self.ast).visit_with(self);
            return;
        }
        let node_flags = self.enter_node(node.node_id());
        self.visit_with_reference_flags(node.left(self.ast), node_flags);
        node.right(self.ast).visit_with(self);
        self.leave_node(NodeKindData::AssignmentPattern(node));
    }

    #[inline]
    fn visit_binding_rest_element(&mut self, node: BindingRestElement) {
        if !CHECK_SYNTAX && !IS_TS {
            node.argument(self.ast).visit_with(self);
            return;
        }
        let node_flags = self.enter_node(node.node_id());
        self.visit_with_reference_flags(node.argument(self.ast), node_flags);
        self.leave_node(NodeKindData::BindingRestElement(node));
    }

    #[inline]
    fn visit_array_pattern(&mut self, node: ArrayPattern) {
        if !CHECK_SYNTAX && !IS_TS {
            node.visit_children_with(self);
            return;
        }
        let node_flags = self.enter_node(node.node_id());
        for element in node.elements(self.ast).iter() {
            if let Some(element) = self.ast.get_node_in_sub_range(element) {
                self.visit_with_reference_flags(element, node_flags);
            }
        }
        if let Some(rest) = node.rest(self.ast) {
            self.visit_with_reference_flags(rest, node_flags);
        }
        self.leave_node(NodeKindData::ArrayPattern(node));
    }

    #[inline]
    fn visit_object_pattern(&mut self, node: ObjectPattern) {
        if !CHECK_SYNTAX && !IS_TS {
            node.visit_children_with(self);
            return;
        }
        let node_flags = self.enter_node(node.node_id());
        for property in node.properties(self.ast).iter() {
            let property = self.ast.get_node_in_sub_range(property);
            self.visit_with_reference_flags(property, node_flags);
        }
        if let Some(rest) = node.rest(self.ast) {
            self.visit_with_reference_flags(rest, node_flags);
        }
        self.leave_node(NodeKindData::ObjectPattern(node));
    }

    #[inline]
    fn visit_binding_property(&mut self, node: BindingProperty) {
        if !CHECK_SYNTAX && !IS_TS {
            let tree = self.ast;
            if node.computed(tree) {
                node.key(tree).visit_with(self);
            }
            node.value(tree).visit_with(self);
            return;
        }
        let node_flags = self.enter_node(node.node_id());
        let computed = node.computed(self.ast);
        if node_flags.space.in_type_position() {
            if CHECK_SYNTAX || computed {
                self.visit_type_member_key(node.key(self.ast), computed);
            }
        } else if CHECK_SYNTAX || computed {
            node.key(self.ast).visit_with(self);
        }
        self.visit_with_reference_flags(node.value(self.ast), node_flags);
        self.leave_node(NodeKindData::BindingProperty(node));
    }

    #[inline]
    fn visit_variable_declaration(&mut self, node: VariableDeclaration) {
        if !CHECK_SYNTAX && !IS_TS {
            let tree = self.ast;
            let saved = {
                let builder = &mut *self.0;
                builder.symbols.enter_variable_declaration(
                    builder.ast,
                    node,
                    &builder.scope,
                    builder.current_scope,
                )
            };
            for declarator in node.declarators(tree).iter() {
                let declarator = tree.get_node_in_sub_range(declarator);
                let id = declarator.id(tree);
                if let NodeKindData::BindingIdentifier(ident) = tree.kind_data(id.node_id()) {
                    let builder = &mut *self.0;
                    builder.symbols.declare_js_binding_identifier(
                        builder.ast,
                        ident,
                        &builder.scope,
                        builder.current_scope,
                    );
                } else {
                    id.visit_with(self);
                }
                if let Some(init) = declarator.init(tree) {
                    init.visit_with(self);
                }
            }
            self.symbols.restore_context(saved);
            return;
        }
        self.enter_node(node.node_id());
        let saved = {
            let builder = &mut *self.0;
            builder.symbols.enter_variable_declaration(
                builder.ast,
                node,
                &builder.scope,
                builder.current_scope,
            )
        };
        node.visit_children_with(self);
        self.symbols.restore_context(saved);
        self.leave_node(NodeKindData::VariableDeclaration(node));
    }

    #[inline]
    fn visit_if_statement(&mut self, node: IfStatement) {
        let tree = self.ast;
        self.enter_node(node.node_id());
        node.test(tree).visit_with(self);
        let consequent = node.consequent(tree);
        if tree.node_kind(consequent.node_id()) == NodeKind::Function {
            let prev = self.annex_b_if_function.replace(consequent.node_id());
            consequent.visit_with(self);
            self.annex_b_if_function = prev;
        } else {
            consequent.visit_with(self);
        }
        if let Some(alternate) = node.alternate(tree) {
            if tree.node_kind(alternate.node_id()) == NodeKind::Function {
                let prev = self.annex_b_if_function.replace(alternate.node_id());
                alternate.visit_with(self);
                self.annex_b_if_function = prev;
            } else {
                alternate.visit_with(self);
            }
        }
        self.leave_node(NodeKindData::IfStatement(node));
    }

    #[inline]
    fn visit_block_statement(&mut self, node: BlockStatement) {
        // 14.15.2 gives catch parameters and the block separate
        // environments. Folding them is unobservable and makes the
        // 14.15.1 conflict a single-scope lookup, except when a
        // parameter expression runs before the block environment:
        //
        //   catch (e)       { let e }   // shared, conflict found
        //   catch ([e = 1]) { let e }   // split; default cannot see let
        let shares_catch_scope = self.catch_shared_body == Some(node.node_id());
        let saved_scope = self.current_scope;
        if !shares_catch_scope {
            let flags = self.inherit_strict_flag();
            self.push_scope(ScopeKind::Block, node.node_id(), flags);
        }
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.current_scope = saved_scope;
        self.leave_node(NodeKindData::BlockStatement(node));
    }

    /// Per section 14.12, the CaseBlock grammar permits at most one DefaultClause.
    fn visit_switch_statement(&mut self, node: SwitchStatement) {
        self.enter_node(node.node_id());
        let tree = self.ast;
        // One case-block scope per switch, shared by every case and
        // created at the first case. Per 14.12.4, the discriminant
        // evaluates before this environment exists:
        //
        //   switch (x) { case 1: let x }
        //   //      ^ outer scope    ^ case-block scope
        node.discriminant(tree).visit_with(self);
        let cases = node.cases(tree);
        let saved_scope = self.current_scope;
        if !cases.is_empty() {
            let flags = self.inherit_strict_flag();
            self.push_scope(ScopeKind::Block, node.node_id(), flags);
            cases.visit_with(self);
        }
        self.leave_node(NodeKindData::SwitchStatement(node));
        self.current_scope = saved_scope;
    }

    fn visit_for_statement(&mut self, node: ForStatement) {
        let saved_scope = self.current_scope;
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.current_scope = saved_scope;
        self.leave_node(NodeKindData::ForStatement(node));
    }

    /// <https://tc39.es/ecma262/#sec-for-in-and-for-of-statements-static-semantics-early-errors>
    fn visit_for_in_statement(&mut self, node: ForInStatement) {
        let saved_scope = self.current_scope;
        let scope_flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), scope_flags);
        self.enter_node(node.node_id());
        if !CHECK_SYNTAX && !IS_TS {
            let tree = self.ast;
            let left = node.left(tree);
            self.visit_js_reference_target(
                left,
                left.node_id(),
                ReferenceFlags::default().write_only(),
            );
            node.right(tree).visit_with(self);
            node.body(tree).visit_with(self);
            self.current_scope = saved_scope;
            return;
        }
        let flags = self.assignment_reference_flags(false);
        self.visit_with_reference_flags(node.left(self.ast), flags);
        node.right(self.ast).visit_with(self);
        node.body(self.ast).visit_with(self);
        self.leave_node(NodeKindData::ForInStatement(node));
        self.current_scope = saved_scope;
    }

    /// <https://tc39.es/ecma262/#sec-for-in-and-for-of-statements-static-semantics-early-errors>
    fn visit_for_of_statement(&mut self, node: ForOfStatement) {
        let saved_scope = self.current_scope;
        let scope_flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), scope_flags);
        self.enter_node(node.node_id());
        if !CHECK_SYNTAX && !IS_TS {
            let tree = self.ast;
            let left = node.left(tree);
            self.visit_js_reference_target(
                left,
                left.node_id(),
                ReferenceFlags::default().write_only(),
            );
            node.right(tree).visit_with(self);
            node.body(tree).visit_with(self);
            self.current_scope = saved_scope;
            return;
        }
        let flags = self.assignment_reference_flags(false);
        self.visit_with_reference_flags(node.left(self.ast), flags);
        node.right(self.ast).visit_with(self);
        node.body(self.ast).visit_with(self);
        self.leave_node(NodeKindData::ForOfStatement(node));
        self.current_scope = saved_scope;
    }

    fn visit_catch_clause(&mut self, node: CatchClause) {
        let tree = self.ast;
        let saved_scope = self.current_scope;
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        self.enter_node(node.node_id());
        let current = self.current_scope;
        self.symbols.enter_catch_clause(current);
        let param = node.param(tree);
        param.visit_with(self);
        if IS_TS {
            node.type_annotation(tree).visit_with(self);
        }
        let body = node.body(tree);
        let shares_scope = param.is_none_or(|param| {
            ecmascript::find_pattern_expression(tree, Some(param.node_id())).is_none()
        });
        if shares_scope {
            let prev = self.catch_shared_body.replace(body.node_id());
            body.visit_with(self);
            self.catch_shared_body = prev;
        } else {
            body.visit_with(self);
        }
        self.symbols.exit_saved_context();
        self.current_scope = saved_scope;
        self.leave_node(NodeKindData::CatchClause(node));
    }

    fn visit_with_statement(&mut self, node: WithStatement) {
        self.enter_node(node.node_id());
        node.object(self.ast).visit_with(self);
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::With, node.node_id(), flags);
        node.body(self.ast).visit_with(self);
        let scope = self.current_scope();
        debug_assert_eq!(scope.node, node.node_id());
        debug_assert_eq!(scope.kind, ScopeKind::With);
        self.pop_scope();
        self.leave_node(NodeKindData::WithStatement(node));
    }

    /// <https://tc39.es/ecma262/#sec-function-definitions-static-semantics-early-errors>
    ///
    /// "It is a Syntax Error if FunctionBodyContainsUseStrict is true and
    /// IsSimpleParameterList of FormalParameters is false."
    fn visit_directive(&mut self, node: Directive) {
        let tree = self.ast;
        if tree.get_utf8(node.value(tree)) == "use strict" {
            self.current_scope_mut().flags.strict = true;
        }
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.leave_node(NodeKindData::Directive(node));
    }

    // https://tc39.es/ecma262/#sec-labelled-statements-static-semantics-early-errors (14.13.1)
    //   LabelledItem : FunctionDeclaration - syntax error unless non-strict + web host (B.3.1).
    // https://tc39.es/ecma262/#sec-if-statement-static-semantics-early-errors (14.6.1)
    //   IsLabelledFunction prevents labelled functions in if/iteration/with bodies.
    // https://tc39.es/ecma262/#sec-functiondeclarations-in-ifstatement-statement-clauses (B.3.3)
    //   Bare FunctionDeclaration in if/else is allowed in non-strict code only.
    fn visit_function(&mut self, node: Function) {
        let tree = self.ast;
        let saved_scope = self.current_scope;
        let annex_b_if_body = self.annex_b_if_function == Some(node.node_id())
            && node.function_type(tree) == FunctionType::FunctionDeclaration;
        let body = node.body(tree);
        let flags = if self.has_retroactive_use_strict(body) {
            ScopeFlags {
                strict: true,
                ..ScopeFlags::default()
            }
        } else {
            self.inherit_strict_flag()
        };
        self.push_function_scope(node.node_id(), flags);
        self.enter_node(node.node_id());
        let saved_ctx = {
            let builder = &mut *self.0;
            builder.symbols.enter_function(
                builder.ast,
                node,
                &builder.scope,
                builder.current_scope,
                annex_b_if_body,
            )
        };
        node.id(tree).visit_with(self);
        if IS_TS {
            node.type_parameters(tree).visit_with(self);
            node.this_param(tree).visit_with(self);
        }
        let params = node.params(tree);
        let has_param_expr = if !CHECK_SYNTAX && !IS_TS {
            self.visit_js_formal_parameters(params)
        } else {
            params.visit_with(self);
            (!params.items(tree).is_empty() || params.rest(tree).is_some())
                && ecmascript::find_parameter_expression(tree, params).is_some()
        };
        if IS_TS {
            node.return_type(tree).visit_with(self);
        }
        self.visit_function_body_with_params(body, has_param_expr);
        self.symbols.restore_context(saved_ctx);
        self.leave_node(NodeKindData::Function(node));
        self.current_scope = saved_scope;
    }

    fn visit_ts_function(&mut self, node: TsFunction) {
        let saved_scope = self.current_scope;
        let flags = self.inherit_strict_flag();
        self.push_function_scope(node.node_id(), flags);
        self.enter_node(node.node_id());
        {
            let builder = &mut *self.0;
            builder.symbols.enter_ts_function(
                builder.ast,
                node,
                &builder.scope,
                builder.current_scope,
            );
        }
        node.id(self.ast).visit_with(self);
        node.type_parameters(self.ast).visit_with(self);
        node.this_param(self.ast).visit_with(self);
        let flags = self.flags_with_space(ReferenceSpace::Typeof);
        self.visit_with_reference_context(node.params(self.ast), flags);
        node.return_type(self.ast).visit_with(self);
        self.symbols.exit_saved_context();
        self.current_scope = saved_scope;
        self.leave_node(NodeKindData::TsFunction(node));
    }

    fn visit_arrow_function_expression(&mut self, node: ArrowFunctionExpression) {
        let tree = self.ast;
        let saved_scope = self.current_scope;
        let body_node = node.body(tree);
        let function_body = match tree.kind_data(body_node.node_id()) {
            NodeKindData::FunctionBody(body) => Some(body),
            _ => None,
        };
        let flags = match function_body {
            Some(body) if self.has_retroactive_use_strict(body) => ScopeFlags {
                strict: true,
                ..ScopeFlags::default()
            },
            _ => self.inherit_strict_flag(),
        };
        self.push_scope(ScopeKind::Function, node.node_id(), flags);
        let export_state = self.symbols.enter_arrow_function_expression();
        self.enter_node(node.node_id());
        if IS_TS {
            node.type_parameters(tree).visit_with(self);
        }
        let params = node.params(tree);
        let has_param_expr = if !CHECK_SYNTAX && !IS_TS {
            self.visit_js_formal_parameters(params)
        } else {
            params.visit_with(self);
            function_body.is_some()
                && (!params.items(tree).is_empty() || params.rest(tree).is_some())
                && ecmascript::find_parameter_expression(tree, params).is_some()
        };
        if IS_TS {
            node.return_type(tree).visit_with(self);
        }
        if let Some(body) = function_body {
            self.visit_function_body_with_params(body, has_param_expr);
        } else {
            body_node.visit_with(self);
        }
        self.symbols.exit_arrow_function_expression(export_state);
        self.current_scope = saved_scope;
        self.leave_node(NodeKindData::ArrowFunctionExpression(node));
    }

    fn visit_ts_this_parameter(&mut self, node: TsThisParameter) {
        self.enter_node(node.node_id());
        // The receiver annotation has the same lookup rules as parameter annotations,
        // although it is stored on the signature and creates no runtime binding.
        self.enter_ts_lookup_view(node.node_id(), ScopeKind::TsSignatureParameter);
        node.visit_children_with(self);
        self.exit_ts_lookup_view(node.node_id());
        self.leave_node(NodeKindData::TsThisParameter(node));
    }

    fn visit_formal_parameters(&mut self, node: FormalParameters) {
        self.enter_node(node.node_id());
        if node.items(self.ast).is_empty() && node.rest(self.ast).is_none() {
            // The function body no longer belongs to the direct export declaration.
            self.symbols.export_state = Default::default();
            self.leave_node(NodeKindData::FormalParameters(node));
            return;
        }
        // Bind parameters to their owner before entering the lookup-only region.
        let current = self.current_scope;
        let saved = self.symbols.enter_formal_parameters(current);
        let parameter_view = IS_TS && self.ast.is_ts();
        if parameter_view {
            self.enter_ts_lookup_view(node.node_id(), ScopeKind::TsSignatureParameter);
        }
        node.visit_children_with(self);
        if parameter_view {
            self.exit_ts_lookup_view(node.node_id());
        }
        self.symbols.exit_formal_parameters(saved);
        self.leave_node(NodeKindData::FormalParameters(node));
    }

    fn visit_function_body(&mut self, node: FunctionBody) {
        self.visit_function_body_with_params(node, false);
    }

    fn visit_class(&mut self, node: Class) {
        let tree = self.ast;
        // Classes are always strict mode (section 15.7.14).
        let flags = ScopeFlags {
            strict: true,
            ..ScopeFlags::default()
        };
        self.push_scope(ScopeKind::Class, node.node_id(), flags);
        self.enter_node(node.node_id());
        {
            let builder = &mut *self.0;
            builder
                .symbols
                .enter_class(builder.ast, node, &builder.scope, builder.current_scope);
        }
        let decorators = node.decorators(tree);
        if !decorators.is_empty() {
            let prev = self.decorator_class_type.replace(node.class_type(tree));
            decorators.visit_with(self);
            self.decorator_class_type = prev;
        }
        node.id(tree).visit_with(self);
        if IS_TS {
            node.type_parameters(tree).visit_with(self);
        }
        node.super_class(tree).visit_with(self);
        if IS_TS {
            node.super_type_arguments(tree).visit_with(self);
            node.implements(tree).visit_with(self);
        }
        node.body(tree).visit_with(self);
        self.symbols.exit_saved_context();
        self.exit_scope(node.node_id());
        self.leave_node(NodeKindData::Class(node));
    }

    /// 15.7.1 Static Semantics: Early Errors.
    /// <https://tc39.es/ecma262/#sec-class-definitions-static-semantics-early-errors>
    ///
    /// `PrototypePropertyNameList` may contain only one `constructor`.
    /// `PrivateBoundIdentifiers` may contain no duplicate entries, except
    /// one getter/setter pair with matching staticness.
    fn visit_class_body(&mut self, node: ClassBody) {
        self.enter_node(node.node_id());
        self.symbols.enter_class_body();
        node.visit_children_with(self);
        self.leave_node(NodeKindData::ClassBody(node));
    }

    #[inline]
    fn visit_property_definition(&mut self, node: PropertyDefinition) {
        self.enter_node(node.node_id());
        let decorators = node.decorators(self.ast);
        decorators.visit_with(self);
        let key = node.key(self.ast);
        let erased = node.declare(self.ast) || node.r#abstract(self.ast);
        if erased {
            self.visit_erased_member_key(key, node.computed(self.ast), !decorators.is_empty());
        } else {
            key.visit_with(self);
        }
        node.type_annotation(self.ast).visit_with(self);
        node.value(self.ast).visit_with(self);
        self.leave_node(NodeKindData::PropertyDefinition(node));
    }

    #[inline]
    fn visit_ts_method_definition(&mut self, node: TsMethodDefinition) {
        self.enter_node(node.node_id());
        let decorators = node.decorators(self.ast);
        decorators.visit_with(self);
        self.visit_erased_member_key(
            node.key(self.ast),
            node.computed(self.ast),
            !decorators.is_empty(),
        );
        node.value(self.ast).visit_with(self);
        self.leave_node(NodeKindData::TsMethodDefinition(node));
    }

    fn visit_static_block(&mut self, node: StaticBlock) {
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::StaticBlock, node.node_id(), flags);
        self.current_scope_mut().flags.arguments_barrier = true;
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.exit_scope(node.node_id());
        self.leave_node(NodeKindData::StaticBlock(node));
    }

    fn visit_decorator(&mut self, node: Decorator) {
        // TS resolves members and parameters at the class, skipping method
        // locals. Only a class declaration's own decorators skip the class;
        // class expressions retain their type parameters and name environment.
        let saved_scope = self.current_scope;
        let class_type = self.decorator_class_type.take();
        let class = self
            .scope
            .ancestors(Some(self.current_scope))
            .find(|&scope| self.scope.get(scope).kind == ScopeKind::Class);
        if let Some(class) = class
            && let Some(outer) = self.scope.get(class).parent
        {
            match class_type {
                Some(ClassType::ClassDeclaration) => {
                    self.current_scope = outer;
                }
                Some(_) => {
                    // Decorators precede ClassTail and do not inherit its strict
                    // mode, even though TS name lookup can see this class.
                    let flags = ScopeFlags {
                        strict: self.scope.get(outer).flags.strict,
                        ..ScopeFlags::default()
                    };
                    self.current_scope = class;
                    self.push_scope(ScopeKind::ClassDecorator, node.node_id(), flags);
                }
                None => self.current_scope = class,
            }
        }
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.decorator_class_type = class_type;
        self.current_scope = saved_scope;
        self.leave_node(NodeKindData::Decorator(node));
    }

    #[inline]
    fn visit_ts_class_implements(&mut self, node: TsClassImplements) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        self.visit_ts_heritage_expression(node.expression(self.ast), node.type_arguments(self.ast));
        self.leave_node(NodeKindData::TsClassImplements(node));
        self.exit_type_position(type_position);
    }

    // https://tc39.es/ecma262/#sec-static-semantics-early-errors
    fn visit_import_declaration(&mut self, node: ImportDeclaration) {
        self.enter_node(node.node_id());
        let builder = &mut *self.0;
        builder
            .symbols
            .enter_import_declaration(builder.ast, node, builder.current_scope);
        node.visit_children_with(self);
        self.symbols.exit_saved_context();
        self.leave_node(NodeKindData::ImportDeclaration(node));
    }

    fn visit_import_specifier(&mut self, node: ImportSpecifier) {
        self.enter_node(node.node_id());
        let builder = &mut *self.0;
        builder.symbols.enter_import_specifier(builder.ast, node);
        node.visit_children_with(self);
        self.symbols.exit_saved_context();
        self.leave_node(NodeKindData::ImportSpecifier(node));
    }

    fn visit_ts_import_equals_declaration(&mut self, node: TsImportEqualsDeclaration) {
        self.enter_node(node.node_id());
        let import_kind = node.import_kind(self.ast);
        let current = self.current_scope;
        self.symbols
            .enter_ts_import_equals_declaration(import_kind, current);
        let mut flags = self.flags_with_space(ReferenceSpace::Any);
        if import_kind == ImportOrExportKind::Type {
            flags = flags.no_access();
        }
        self.visit_with_reference_flags(node.id(self.ast), flags);
        let target_flags = flags.with_space(ReferenceSpace::Namespace);
        self.visit_with_reference_flags(node.module_reference(self.ast), target_flags);
        let tree = self.ast;
        self.symbols.record_ts_import_equals_target(tree, node);
        self.symbols.exit_saved_context();
        self.leave_node(NodeKindData::TsImportEqualsDeclaration(node));
    }

    fn visit_export_named_declaration(&mut self, node: ExportNamedDeclaration) {
        self.enter_node(node.node_id());
        let tree = self.ast;
        self.symbols.enter_export_named_declaration(tree, node);
        let prev = self.current_export_named.replace(node);
        node.visit_children_with(self);
        self.current_export_named = prev;
        self.symbols.exit_export_declaration();
        self.leave_node(NodeKindData::ExportNamedDeclaration(node));
    }

    fn visit_export_default_declaration(&mut self, node: ExportDefaultDeclaration) {
        self.enter_node(node.node_id());
        self.symbols.enter_export_default_declaration();
        let declaration = node.declaration(self.ast);
        if !CHECK_SYNTAX && !IS_TS {
            if let Some(expr) = declaration.as_expr(self.ast)
                && export_expression_space(self.ast, expr.node_id()) == ReferenceSpace::Any
            {
                self.visit_js_reference_target(
                    expr,
                    expr.node_id(),
                    ReferenceFlags::default().with_space(ReferenceSpace::Any),
                );
            } else {
                declaration.visit_with(self);
            }
            self.symbols.exit_export_declaration();
            return;
        }
        let space = declaration
            .as_expr(self.ast)
            .map_or(ReferenceSpace::Value, |expression| {
                export_expression_space(self.ast, expression.node_id())
            });
        let flags = self.flags_with_space(space);
        self.visit_with_reference_flags(declaration, flags);
        self.symbols.exit_export_declaration();
        self.leave_node(NodeKindData::ExportDefaultDeclaration(node));
    }

    fn visit_export_all_declaration(&mut self, node: ExportAllDeclaration) {
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.leave_node(NodeKindData::ExportAllDeclaration(node));
    }

    #[inline]
    fn visit_export_specifier(&mut self, node: ExportSpecifier) {
        self.enter_node(node.node_id());
        let declaration = self.current_export_named;
        let type_only = node.export_kind(self.ast) == ImportOrExportKind::Type
            || declaration.is_some_and(|declaration| {
                declaration.export_kind(self.ast) == ImportOrExportKind::Type
            });
        let mut flags = self.flags_with_space(ReferenceSpace::Any);
        if type_only {
            flags = flags.no_access();
        }
        if declaration.is_some_and(|declaration| declaration.source(self.ast).is_none()) {
            let builder = &mut *self.0;
            builder.symbols.add_local_export_reference(
                builder.ast,
                node,
                &builder.scope,
                builder.current_scope,
                flags,
                type_only,
            );
        }
        self.visit_with_reference_flags(node.local(self.ast), flags);
        node.exported(self.ast).visit_with(self);
        self.leave_node(NodeKindData::ExportSpecifier(node));
    }

    #[inline]
    fn visit_ts_export_assignment(&mut self, node: TsExportAssignment) {
        self.enter_node(node.node_id());
        let expression = node.expression(self.ast);
        let space = export_expression_space(self.ast, expression.node_id());
        let flags = self.flags_with_space(space);
        self.visit_with_reference_flags(expression, flags);
        self.leave_node(NodeKindData::TsExportAssignment(node));
    }

    fn visit_ts_enum_declaration(&mut self, node: TsEnumDeclaration) {
        self.enter_node(node.node_id());
        {
            let builder = &mut *self.0;
            builder
                .symbols
                .enter_ts_enum_declaration(builder.ast, node, builder.current_scope);
        }
        let id = node.id(self.ast);
        id.visit_with(self);
        let owner = self
            .symbols
            .symbol_of_node(id.node_id())
            .expect("an enum declaration has a symbol");
        self.symbols.enter_ts_enum_members(owner);
        node.body(self.ast).visit_with(self);
        self.symbols.exit_ts_enum_members(owner);
        self.symbols.exit_saved_context();
        self.leave_node(NodeKindData::TsEnumDeclaration(node));
    }

    fn visit_ts_enum_body(&mut self, node: TsEnumBody) {
        // TSC resolves unqualified member references inside the body.
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        self.enter_node(node.node_id());
        let current = self.current_scope;
        self.symbols.enter_ts_enum_body(current);
        node.visit_children_with(self);
        self.exit_scope(node.node_id());
        self.leave_node(NodeKindData::TsEnumBody(node));
    }

    fn visit_ts_enum_member(&mut self, node: TsEnumMember) {
        self.enter_node(node.node_id());
        let prepared = {
            let builder = &mut *self.0;
            builder.symbols.prepare_ts_enum_member(
                builder.ast,
                node,
                &builder.scope,
                builder.current_scope,
            )
        };
        if let Some(prepared) = prepared {
            if CHECK_SYNTAX && self.check_syntax.redeclarations() {
                declarations::check_prepared_redeclaration(self.0, prepared);
            }
            let tree = self.ast;
            self.symbols.declare_prepared_ts_enum_member(tree, prepared);
        }
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsEnumMember(node));
    }

    fn visit_ts_module_declaration(&mut self, node: TsModuleDeclaration) {
        self.enter_node(node.node_id());
        {
            let builder = &mut *self.0;
            builder
                .symbols
                .enter_ts_module_declaration(builder.ast, node, builder.current_scope);
        }
        let name = node.id(self.ast);
        let was_in_ts_module_name = std::mem::replace(&mut self.in_ts_module_name, true);
        name.visit_with(self);
        self.in_ts_module_name = was_in_ts_module_name;
        node.attributes(self.ast).visit_with(self);
        let tree = self.ast;
        let declarations = self.symbols.enter_ts_module_body(tree, node);
        if CHECK_SYNTAX && self.check_syntax.redeclarations() {
            for prepared in declarations {
                declarations::check_prepared_redeclaration(self.0, prepared);
            }
        }
        node.body(self.ast).visit_with(self);
        self.symbols.exit_ts_module_body();
        self.symbols.exit_saved_context();
        self.leave_node(NodeKindData::TsModuleDeclaration(node));
    }

    fn visit_ts_module_block(&mut self, node: TsModuleBlock) {
        self.ts_namespace_depth += 1;
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::TsModule, node.node_id(), flags);
        self.enter_node(node.node_id());
        let current = self.current_scope;
        self.symbols.enter_ts_module_block(current);
        node.visit_children_with(self);
        debug_assert!(self.ts_namespace_depth > 0);
        self.exit_scope(node.node_id());
        self.ts_namespace_depth -= 1;
        self.leave_node(NodeKindData::TsModuleBlock(node));
    }

    fn visit_ts_global_declaration(&mut self, node: TsGlobalDeclaration) {
        self.enter_node(node.node_id());
        let tree = self.ast;
        self.symbols.enter_ts_global_declaration(tree, node);
        node.visit_children_with(self);
        self.symbols.exit_ts_global_declaration();
        self.leave_node(NodeKindData::TsGlobalDeclaration(node));
    }

    fn visit_ts_namespace_export_declaration(&mut self, node: TsNamespaceExportDeclaration) {
        self.enter_node(node.node_id());
        if self.symbols.in_unsupported_ts_external_module() {
            self.leave_node(NodeKindData::TsNamespaceExportDeclaration(node));
            return;
        }
        {
            let builder = &mut *self.0;
            builder
                .symbols
                .record_ts_global_export(builder.ast, node, builder.current_scope);
        }
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsNamespaceExportDeclaration(node));
    }

    fn visit_ts_type_alias_declaration(&mut self, node: TsTypeAliasDeclaration) {
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        self.enter_node(node.node_id());
        {
            let builder = &mut *self.0;
            builder.symbols.enter_ts_type_alias_declaration(
                builder.ast,
                node,
                &builder.scope,
                builder.current_scope,
            );
        }
        node.visit_children_with(self);
        self.symbols.exit_saved_context();
        self.exit_scope(node.node_id());
        self.leave_node(NodeKindData::TsTypeAliasDeclaration(node));
    }

    fn visit_ts_interface_declaration(&mut self, node: TsInterfaceDeclaration) {
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        self.enter_node(node.node_id());
        {
            let builder = &mut *self.0;
            builder.symbols.enter_ts_interface_declaration(
                builder.ast,
                node,
                &builder.scope,
                builder.current_scope,
            );
        }
        node.visit_children_with(self);
        self.symbols.exit_saved_context();
        self.exit_scope(node.node_id());
        self.leave_node(NodeKindData::TsInterfaceDeclaration(node));
    }

    #[inline]
    fn visit_ts_interface_heritage(&mut self, node: TsInterfaceHeritage) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        self.visit_ts_heritage_expression(node.expression(self.ast), node.type_arguments(self.ast));
        self.leave_node(NodeKindData::TsInterfaceHeritage(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_interface_body(&mut self, node: TsInterfaceBody) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsInterfaceBody(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_type_annotation(&mut self, node: TsTypeAnnotation) {
        let signature_return = self.current_node().is_some_and(|parent| {
            matches!(
                self.ast.node_kind(parent),
                NodeKind::Function
                    | NodeKind::TsFunction
                    | NodeKind::ArrowFunctionExpression
                    | NodeKind::TsFunctionType
                    | NodeKind::TsConstructorType
                    | NodeKind::TsMethodSignature
                    | NodeKind::TsCallSignatureDeclaration
                    | NodeKind::TsConstructSignatureDeclaration
                    | NodeKind::TsIndexSignature
            )
        });
        let view = signature_return.then_some(ScopeKind::TsSignatureReturn);
        if let Some(view) = view {
            self.enter_ts_lookup_view(node.node_id(), view);
        }
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        if view.is_some() {
            self.exit_ts_lookup_view(node.node_id());
        }
        self.leave_node(NodeKindData::TsTypeAnnotation(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_type_reference(&mut self, node: TsTypeReference) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsTypeReference(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_qualified_name(&mut self, node: TsQualifiedName) {
        if self.in_ts_module_name {
            self.enter_node(node.node_id());
            node.visit_children_with(self);
            self.leave_node(NodeKindData::TsQualifiedName(node));
            return;
        }
        // Qualified names also occur in runtime import-equals targets. The
        // enclosing syntax determines access; qualification only narrows lookup.
        let node_flags = self.enter_node(node.node_id());
        let space = match node_flags.space {
            ReferenceSpace::Value | ReferenceSpace::Type | ReferenceSpace::Namespace => {
                ReferenceSpace::Namespace
            }
            space => space,
        };
        let flags = node_flags.with_space(space);
        self.visit_with_reference_flags(node.left(self.ast), flags);
        node.right(self.ast).visit_with(self);
        self.leave_node(NodeKindData::TsQualifiedName(node));
    }

    #[inline]
    fn visit_ts_type_query(&mut self, node: TsTypeQuery) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        let flags = self.flags_with_space(ReferenceSpace::Typeof);
        self.visit_with_reference_flags(node.expr_name(self.ast), flags);
        node.type_arguments(self.ast).visit_with(self);
        self.leave_node(NodeKindData::TsTypeQuery(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_import_type(&mut self, node: TsImportType) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsImportType(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_type_parameter(&mut self, node: TsTypeParameter) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        let parent = self.parent();
        {
            let builder = &mut *self.0;
            builder.symbols.enter_ts_type_parameter(
                builder.ast,
                parent,
                &builder.scope,
                builder.current_scope,
            );
        }
        node.name(self.ast).visit_with(self);
        let infer =
            parent.is_some_and(|parent| self.ast.node_kind(parent) == NodeKind::TsInferType);
        if infer {
            self.enter_ts_lookup_view(node.node_id(), ScopeKind::TsInferConstraint);
            let builder = &mut *self.0;
            builder.symbols.expose_ts_infer_parameter(
                builder.ast,
                node.name(builder.ast),
                &builder.scope,
                builder.current_scope,
            );
        }
        node.constraint(self.ast).visit_with(self);
        node.default(self.ast).visit_with(self);
        if infer {
            self.exit_ts_lookup_view(node.node_id());
        }
        self.symbols.exit_saved_context();
        self.leave_node(NodeKindData::TsTypeParameter(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_type_parameter_declaration(&mut self, node: TsTypeParameterDeclaration) {
        let type_position = self.enter_type_position();
        self.enter_ts_lookup_view(node.node_id(), ScopeKind::TsTypeParameters);
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.exit_ts_lookup_view(node.node_id());
        self.leave_node(NodeKindData::TsTypeParameterDeclaration(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_type_parameter_instantiation(&mut self, node: TsTypeParameterInstantiation) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsTypeParameterInstantiation(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_literal_type(&mut self, node: TsLiteralType) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsLiteralType(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_template_literal_type(&mut self, node: TsTemplateLiteralType) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsTemplateLiteralType(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_array_type(&mut self, node: TsArrayType) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsArrayType(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_indexed_access_type(&mut self, node: TsIndexedAccessType) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsIndexedAccessType(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_tuple_type(&mut self, node: TsTupleType) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsTupleType(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_named_tuple_member(&mut self, node: TsNamedTupleMember) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsNamedTupleMember(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_optional_type(&mut self, node: TsOptionalType) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        if CHECK_SYNTAX && !self.check_syntax.is_empty() {
            ts::check_tuple_optional_type(self.0, node);
        }
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsOptionalType(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_rest_type(&mut self, node: TsRestType) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        if CHECK_SYNTAX && !self.check_syntax.is_empty() {
            ts::check_tuple_rest_type(self.0, node);
        }
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsRestType(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_js_doc_nullable_type(&mut self, node: TsJsDocNullableType) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsJsDocNullableType(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_js_doc_non_nullable_type(&mut self, node: TsJsDocNonNullableType) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsJsDocNonNullableType(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_js_doc_unknown_type(&mut self, node: TsJsDocUnknownType) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsJsDocUnknownType(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_union_type(&mut self, node: TsUnionType) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsUnionType(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_intersection_type(&mut self, node: TsIntersectionType) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsIntersectionType(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_infer_type(&mut self, node: TsInferType) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsInferType(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_type_operator(&mut self, node: TsTypeOperator) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsTypeOperator(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_parenthesized_type(&mut self, node: TsParenthesizedType) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsParenthesizedType(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_type_literal(&mut self, node: TsTypeLiteral) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsTypeLiteral(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_property_signature(&mut self, node: TsPropertySignature) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        self.visit_type_member_key(node.key(self.ast), node.computed(self.ast));
        node.type_annotation(self.ast).visit_with(self);
        self.leave_node(NodeKindData::TsPropertySignature(node));
        self.exit_type_position(type_position);
    }

    fn visit_ts_type_predicate(&mut self, node: TsTypePredicate) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        {
            let builder = &mut *self.0;
            builder.symbols.add_ts_type_predicate_reference(
                builder.ast,
                node,
                &builder.scope,
                builder.current_scope,
            );
        }
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsTypePredicate(node));
        self.exit_type_position(type_position);
    }

    fn visit_ts_conditional_type(&mut self, node: TsConditionalType) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        node.check_type(self.ast).visit_with(self);
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        let extends = node.extends_type(self.ast);
        self.enter_ts_lookup_view(extends.node_id(), ScopeKind::TsConditionalExtends);
        extends.visit_with(self);
        self.exit_ts_lookup_view(extends.node_id());
        node.true_type(self.ast).visit_with(self);
        self.exit_scope(node.node_id());
        node.false_type(self.ast).visit_with(self);
        self.leave_node(NodeKindData::TsConditionalType(node));
        self.exit_type_position(type_position);
    }

    fn visit_ts_function_type(&mut self, node: TsFunctionType) {
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        let current = self.current_scope;
        self.symbols.enter_ts_function_type(current);
        node.visit_children_with(self);
        self.symbols.exit_saved_context();
        self.exit_scope(node.node_id());
        self.leave_node(NodeKindData::TsFunctionType(node));
        self.exit_type_position(type_position);
    }

    fn visit_ts_constructor_type(&mut self, node: TsConstructorType) {
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        let current = self.current_scope;
        self.symbols.enter_ts_constructor_type(current);
        node.visit_children_with(self);
        self.symbols.exit_saved_context();
        self.exit_scope(node.node_id());
        self.leave_node(NodeKindData::TsConstructorType(node));
        self.exit_type_position(type_position);
    }

    fn visit_ts_mapped_type(&mut self, node: TsMappedType) {
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        let parent = self.parent();
        {
            let builder = &mut *self.0;
            builder.symbols.enter_ts_mapped_type(
                builder.ast,
                parent,
                &builder.scope,
                builder.current_scope,
            );
        }
        node.visit_children_with(self);
        self.symbols.exit_saved_context();
        self.exit_scope(node.node_id());
        self.leave_node(NodeKindData::TsMappedType(node));
        self.exit_type_position(type_position);
    }

    fn visit_ts_method_signature(&mut self, node: TsMethodSignature) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        self.visit_type_member_key(node.key(self.ast), node.computed(self.ast));
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        let current = self.current_scope;
        self.symbols.enter_ts_method_signature(current);
        node.type_parameters(self.ast).visit_with(self);
        node.this_param(self.ast).visit_with(self);
        node.params(self.ast).visit_with(self);
        node.return_type(self.ast).visit_with(self);
        self.symbols.exit_saved_context();
        self.exit_scope(node.node_id());
        self.leave_node(NodeKindData::TsMethodSignature(node));
        self.exit_type_position(type_position);
    }

    fn visit_ts_call_signature_declaration(&mut self, node: TsCallSignatureDeclaration) {
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        let current = self.current_scope;
        self.symbols.enter_ts_call_signature_declaration(current);
        node.visit_children_with(self);
        self.symbols.exit_saved_context();
        self.exit_scope(node.node_id());
        self.leave_node(NodeKindData::TsCallSignatureDeclaration(node));
        self.exit_type_position(type_position);
    }

    fn visit_ts_construct_signature_declaration(&mut self, node: TsConstructSignatureDeclaration) {
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        let current = self.current_scope;
        self.symbols
            .enter_ts_construct_signature_declaration(current);
        node.visit_children_with(self);
        self.symbols.exit_saved_context();
        self.exit_scope(node.node_id());
        self.leave_node(NodeKindData::TsConstructSignatureDeclaration(node));
        self.exit_type_position(type_position);
    }

    fn visit_ts_index_signature(&mut self, node: TsIndexSignature) {
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        let current = self.current_scope;
        self.symbols.enter_ts_index_signature(current);
        node.visit_children_with(self);
        self.symbols.exit_saved_context();
        self.exit_scope(node.node_id());
        self.leave_node(NodeKindData::TsIndexSignature(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_jsx_identifier(&mut self, _node: JsxIdentifier) {
        self.take_reference_flags();
    }

    #[inline]
    fn visit_jsx_text(&mut self, _node: JsxText) {
        self.take_reference_flags();
    }

    fn visit_jsx_element(&mut self, node: swc_next_ecma_ast::JsxElement) {
        self.enter_node(node.node_id());
        let current = self.current_scope;
        self.symbols
            .record_jsx_usage(node.node_id(), current, false);
        node.visit_children_with(self);
        self.leave_node(NodeKindData::JsxElement(node));
    }

    fn visit_jsx_fragment(&mut self, node: swc_next_ecma_ast::JsxFragment) {
        self.enter_node(node.node_id());
        let current = self.current_scope;
        self.symbols.record_jsx_usage(node.node_id(), current, true);
        node.visit_children_with(self);
        self.leave_node(NodeKindData::JsxFragment(node));
    }

    fn visit_jsx_opening_element(&mut self, node: JsxOpeningElement) {
        self.enter_node(node.node_id());
        {
            let builder = &mut *self.0;
            builder.symbols.add_jsx_opening_element_reference(
                builder.ast,
                node,
                builder.current_scope,
            );
        }
        node.visit_children_with(self);
        self.leave_node(NodeKindData::JsxOpeningElement(node));
    }

    fn visit_jsx_closing_element(&mut self, node: JsxClosingElement) {
        self.enter_node(node.node_id());
        {
            let builder = &mut *self.0;
            builder.symbols.add_jsx_closing_element_reference(
                builder.ast,
                node,
                builder.current_scope,
            );
        }
        node.visit_children_with(self);
        self.leave_node(NodeKindData::JsxClosingElement(node));
    }
}

fn export_expression_space(tree: &Ast<'_>, expression: NodeId) -> ReferenceSpace {
    let expression = crate::ecmascript::unwrap_parentheses(tree, expression);
    if tree.node_kind(expression) == NodeKind::IdentifierReference {
        ReferenceSpace::Any
    } else {
        ReferenceSpace::Value
    }
}

/// Extracts the name from a ModuleExportName: an IdentifierName,
/// IdentifierReference, or StringLiteral.
fn module_export_name<'b>(tree: &'b Ast<'_>, node: NodeId) -> &'b [u8] {
    match tree.kind_data(node) {
        NodeKindData::IdentifierName(identifier) => tree.get_utf8(identifier.name(tree)).as_bytes(),
        NodeKindData::IdentifierReference(identifier) => {
            tree.get_utf8(identifier.name(tree)).as_bytes()
        }
        NodeKindData::StringLiteral(literal) => tree.get_wtf8(literal.value(tree)).as_bytes(),
        _ => b"",
    }
}

struct ReportOptions {
    severity: Severity,
    help: Option<Cow<'static, str>>,
    labels: Vec<Label>,
}

impl Default for ReportOptions {
    fn default() -> Self {
        Self {
            severity: Severity::Error,
            help: None,
            labels: Vec::new(),
        }
    }
}
