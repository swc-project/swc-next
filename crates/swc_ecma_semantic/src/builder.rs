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
    ForInStatement, ForOfStatement, ForStatement, FormalParameterItem, FormalParameterItemData,
    FormalParameterRest, FormalParameters, Function, FunctionBody, FunctionType, IdentifierName,
    IdentifierReference, IfStatement, ImportDeclaration, ImportOrExportKind, ImportSpecifier,
    JsxAttributeItemData, JsxAttributeValueData, JsxChild, JsxChildData, JsxClosingElement,
    JsxElement, JsxExpressionData, JsxFragment, JsxOpeningElement, Label, MemberExpression,
    MethodDefinition, NodeId, NodeKind, NodeKindData, ObjectExpression, ObjectPattern,
    ObjectPropertyKindData, ParenthesizedExpression, Program, PropertyDefinition, PropertyKey,
    PropertyKeyData, ScopeId, Severity, Span, StaticBlock, Stmt, SubRange, SwitchStatement,
    ThisExpression, TsArrayType, TsAsExpression, TsCallSignatureDeclaration, TsClassImplements,
    TsConditionalType, TsConstructSignatureDeclaration, TsConstructorType, TsEnumBody,
    TsEnumDeclaration, TsEnumMember, TsExportAssignment, TsFunction, TsFunctionType,
    TsGlobalDeclaration, TsImportEqualsDeclaration, TsImportType, TsIndexSignature,
    TsIndexedAccessType, TsInferType, TsInterfaceBody, TsInterfaceDeclaration, TsInterfaceHeritage,
    TsIntersectionType, TsJsDocNonNullableType, TsJsDocNullableType, TsLiteralType, TsMappedType,
    TsMethodDefinition, TsMethodSignature, TsModuleBlock, TsModuleDeclaration, TsModuleNameData,
    TsNamedTupleMember, TsNamespaceExportDeclaration, TsNonNullExpression, TsOptionalType,
    TsParameterProperty, TsParenthesizedType, TsPropertySignature, TsQualifiedName, TsRestType,
    TsSatisfiesExpression, TsTemplateLiteralType, TsThisParameter, TsTupleType, TsType,
    TsTypeAliasDeclaration, TsTypeAnnotation, TsTypeAssertion, TsTypeLiteral, TsTypeOperator,
    TsTypeParameter, TsTypeParameterDeclaration, TsTypeParameterInstantiation, TsTypePredicate,
    TsTypeQuery, TsTypeReference, TsUnionType, UnaryExpression, UnaryOperator, UpdateExpression,
    VariableDeclaration, VariableKind, Visit, VisitWith, WithStatement,
};

use crate::{
    ReferenceFlags, ReferenceSpace, Semantic, SymbolFlags, SyntaxChecks,
    binder::{Excludes, ExportState, PreparedDeclaration, SymbolTracker},
    ecmascript,
    scope::{Scope, ScopeFlags, ScopeKind, ScopeTree},
};

pub struct SemanticBuilder<'traverse, 'a> {
    pub(crate) exported_names: FxHashMap<&'traverse [u8], NodeId>,
    pub(crate) export_specifiers: Vec<ExportSpecifier>,
    pub(crate) diagnostics: Vec<Diagnostic>,
    pub(crate) scope: ScopeTree<'a>,
    pub(crate) symbols: SymbolTracker<'a>,
    current_scope: ScopeId,
    // Type syntax and erased value expressions save and restore this default.
    default_reference_flags: ReferenceFlags,
    ts_namespace_depth: u32,
    reference_flags: ReferenceFlags,
    pub(crate) ast: &'traverse Ast<'a>,
    path: Vec<NodeId>,
    pub(crate) check_syntax: SyntaxChecks,
    has_checks: bool,
    is_ts: bool,
    in_ts_module_name: bool,
    annex_b_if_function: Option<NodeId>,
    catch_shared_body: Option<NodeId>,
    decorator_class_type: Option<ClassType>,
    current_export_named: Option<ExportNamedDeclaration>,
    ts_return_annotation: Option<NodeId>,
    ts_infer_type_param: Option<NodeId>,
}

impl<'traverse, 'a> SemanticBuilder<'traverse, 'a> {
    pub fn new(ast: &'traverse Ast<'a>, check_syntax: SyntaxChecks) -> Self {
        let scope = ScopeTree::init(ast);
        let current_scope = ScopeId::from_usize(scope.list.len() - 1);
        let mut symbols = SymbolTracker::init(ast);
        for (id, scope) in scope.list.iter_enumerated() {
            symbols.record_scope(scope.node, id);
        }
        let has_checks = !check_syntax.is_empty();
        let is_ts = ast.is_ts();
        let path_capacity = if has_checks || is_ts { 64 } else { 0 };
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
            has_checks,
            is_ts,
            in_ts_module_name: false,
            annex_b_if_function: None,
            catch_shared_body: None,
            decorator_class_type: None,
            current_export_named: None,
            ts_return_annotation: None,
            ts_infer_type_param: None,
        }
    }

    pub fn visit_program(&mut self) {
        let root = self.ast.root_program();
        root.visit_with(self);
    }

    pub fn build(mut self) -> (Semantic<'a>, Vec<Diagnostic>) {
        self.finish();
        let semantic = self.symbols.finalize(self.ast, self.scope);
        (semantic, self.diagnostics)
    }

    pub fn into_diagnostics(mut self) -> Vec<Diagnostic> {
        self.finish();
        self.diagnostics
    }

    fn finish(&mut self) {
        self.symbols.bind_annex_b_functions(self.ast, &self.scope);
        debug_assert!(self.path.is_empty());
    }

    #[inline]
    pub(crate) fn parent(&self) -> Option<NodeId> {
        self.path.iter().rev().nth(1).copied()
    }

    #[inline]
    pub(crate) fn current_node(&self) -> Option<NodeId> {
        self.path.last().copied()
    }

    #[inline]
    pub(crate) fn ancestors(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.path.iter().rev().copied()
    }

    #[inline]
    pub(crate) fn is_strict(&self) -> bool {
        self.current_scope().flags.contains(ScopeFlags::STRICT)
    }

    #[inline]
    pub(crate) fn in_ts_namespace(&self) -> bool {
        self.ts_namespace_depth > 0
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

    fn unresolved_export_message(&self, name: &[u8]) -> String {
        self.fmt(format_args!(
            "Export '{}' is not defined",
            String::from_utf8_lossy(name)
        ))
    }

    /// Kept out-of-line so syntax checks do not bloat hot binding code.
    #[inline(never)]
    fn check_binding_identifier_cold(
        &mut self,
        node: BindingIdentifier,
    ) -> Option<PreparedDeclaration> {
        self.enter_node(node.node_id());
        let tree = self.ast;
        let name = tree.get_utf8(node.name(tree)).as_bytes();
        let prepared = js::check_binding_identifier(self, node, name);
        if tree.is_ts() && name == b"await" {
            ts::check_contextual_await(
                self,
                node.node_id(),
                "'await' cannot be used as a binding identifier here",
            );
        }
        let current = self.path.pop();
        debug_assert_eq!(current, Some(node.node_id()));
        prepared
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

    #[inline(always)]
    fn record_identifier_reference(&mut self, node: IdentifierReference, flags: ReferenceFlags) {
        if !self.is_ts {
            self.symbols
                .add_js_identifier_reference(self.ast, node, self.current_scope, flags);
        } else {
            self.symbols
                .add_identifier_reference(self.ast, node, self.current_scope, flags);
        }
    }

    /// Type syntax uses type defaults; erased computed keys use expression defaults.
    #[inline]
    pub(crate) fn in_type_position(&self) -> bool {
        self.default_reference_flags.space == ReferenceSpace::Type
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

    #[inline(always)]
    fn assignment_reference_flags_fast<const IS_TS: bool>(&self, read: bool) -> ReferenceFlags {
        if !IS_TS {
            if read {
                ReferenceFlags::default().read_write()
            } else {
                ReferenceFlags::default().write_only()
            }
        } else {
            self.assignment_reference_flags(read)
        }
    }

    #[inline(always)]
    fn push_block_scope(&mut self, node: NodeId) -> ScopeId {
        self.push_block_scope_fast::<true>(node)
    }

    #[inline(always)]
    fn push_block_scope_fast<const IS_TS: bool>(&mut self, node: NodeId) -> ScopeId {
        let saved = self.current_scope;
        let parent = self.scope.get(saved);
        let mask = if IS_TS {
            ScopeFlags::STRICT | ScopeFlags::IN_TS_LOOKUP_VIEW
        } else {
            ScopeFlags::STRICT
        };
        let id = self.scope.push_scope_with_hoist(
            saved,
            ScopeKind::Block,
            node,
            parent.flags & mask,
            parent.hoist_target,
        );
        self.current_scope = id;
        self.symbols.record_scope(node, id);
        saved
    }

    #[inline(always)]
    fn push_function_scope_js(&mut self, node: NodeId, flags: ScopeFlags) -> ScopeId {
        let saved = self.current_scope;
        let hoist_target = self.scope.list.next_idx();
        let id =
            self.scope
                .push_scope_with_hoist(saved, ScopeKind::Function, node, flags, hoist_target);
        self.current_scope = id;
        self.symbols.record_scope(node, id);
        saved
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
            flags | ScopeFlags::ARGUMENTS_BARRIER,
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
    pub(crate) fn current_scope(&self) -> Scope {
        self.scope.get(self.current_scope)
    }

    #[inline]
    // Mutable view used while collecting strict-mode flags.
    fn current_scope_mut(&mut self) -> &mut Scope {
        &mut self.scope.list[self.current_scope]
    }

    #[inline]
    fn inherit_strict_flag(&self) -> ScopeFlags {
        self.current_scope().flags & ScopeFlags::STRICT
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
    fn enter_ts_container(&mut self, node: NodeId) {
        if !self.has_checks && self.is_ts {
            self.path.push(node);
        }
    }

    #[inline(always)]
    fn leave_ts_container(&mut self, node: NodeId) {
        if !self.has_checks && self.is_ts {
            let current = self.path.pop();
            debug_assert_eq!(current, Some(node));
        }
    }

    #[inline(always)]
    fn take_reference_flags(&mut self) -> ReferenceFlags {
        let flags = self.reference_flags;
        self.reference_flags = self.default_reference_flags;
        flags
    }

    #[inline(always)]
    fn enter_node(&mut self, node: NodeId) -> ReferenceFlags {
        if self.has_checks {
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
        if !self.has_checks {
            let stmts = node.body(self.ast);
            if self.is_ts {
                self.visit_stmt_list_fast::<true>(stmts);
            } else {
                self.visit_stmt_list_fast::<false>(stmts);
            }
        } else {
            node.visit_children_with(self);
        }
        if has_param_expr {
            let current = self.current_scope;
            self.symbols.link_parameter_vars(&self.scope, current);
            self.current_scope = saved_scope;
        }
        self.leave_node(NodeKindData::FunctionBody(node));
    }

    #[inline]
    fn visit_function_body_js_fast(
        &mut self,
        node: FunctionBody,
        stmts: SubRange<Stmt>,
        has_param_expr: bool,
    ) {
        if !has_param_expr {
            self.visit_stmt_list_fast::<false>(stmts);
            return;
        }
        self.visit_function_body_js_with_param_expr(node, stmts);
    }

    #[cold]
    fn visit_function_body_js_with_param_expr(
        &mut self,
        node: FunctionBody,
        stmts: SubRange<Stmt>,
    ) {
        let saved_scope = self.current_scope;
        let flags = self.inherit_strict_flag();
        let hoist_target = self.scope.list.next_idx();
        let body_scope = self.scope.push_scope_with_hoist(
            saved_scope,
            ScopeKind::FunctionBody,
            node.node_id(),
            flags,
            hoist_target,
        );
        self.current_scope = body_scope;
        self.symbols.record_scope(node.node_id(), body_scope);
        self.scope.list[saved_scope].function_body = Some(body_scope);
        self.visit_stmt_list_fast::<false>(stmts);
        self.symbols.link_parameter_vars(&self.scope, body_scope);
        self.current_scope = saved_scope;
    }

    #[cold]
    #[inline(never)]
    fn visit_ts_parameter_property_js_cold(
        &mut self,
        prop: TsParameterProperty,
        current: ScopeId,
    ) -> bool {
        let tree = self.ast;
        let saved = self.symbols.enter_formal_parameters(current);
        prop.visit_with(self);
        self.symbols.restore_context(saved);
        let inner = prop.parameter(tree);
        inner.initializer(tree).is_some()
            || ecmascript::find_pattern_expression(tree, Some(inner.pattern(tree).node_id()))
                .is_some()
    }

    /// Pure-JS fast path (`!has_checks && !is_ts`): binds simple parameters
    /// directly and tracks default/computed expressions in one pass.
    fn visit_formal_parameters_js_fast(
        &mut self,
        items: SubRange<FormalParameterItem>,
        rest: Option<FormalParameterRest>,
    ) -> bool {
        let tree = self.ast;
        if items.is_empty() && rest.is_none() {
            self.symbols.export_state = Default::default();
            return false;
        }
        let current = self.current_scope;
        let mut has_param_expr = false;
        for item in items.iter() {
            let item = tree.get_node_in_sub_range(item);
            match tree.formal_parameter_item_data(item) {
                FormalParameterItemData::FormalParameter(param) => {
                    debug_assert!(param.decorators(tree).is_empty());
                    debug_assert!(param.type_annotation(tree).is_none());
                    let pattern_id = param.pattern(tree).node_id();
                    if let NodeKindData::BindingIdentifier(ident) = tree.kind_data(pattern_id) {
                        self.symbols.declare_js_simple_binding(
                            tree,
                            ident,
                            current,
                            SymbolFlags::FUNCTION_SCOPED_VAR | SymbolFlags::PARAMETER,
                            Excludes::PARAMETER,
                        );
                    } else {
                        let saved = self.symbols.enter_formal_parameters(current);
                        param.pattern(tree).visit_with(self);
                        self.symbols.restore_context(saved);
                        if !has_param_expr
                            && ecmascript::find_pattern_expression(tree, Some(pattern_id)).is_some()
                        {
                            has_param_expr = true;
                        }
                    }
                    if let Some(init) = param.initializer(tree) {
                        has_param_expr = true;
                        self.visit_expr_inline::<false>(init.node_id());
                    }
                }
                FormalParameterItemData::TsParameterProperty(prop) => {
                    if self.visit_ts_parameter_property_js_cold(prop, current) {
                        has_param_expr = true;
                    }
                }
            }
        }
        if let Some(rest) = rest {
            let arg_id = rest.argument(tree).node_id();
            if let NodeKindData::BindingIdentifier(ident) = tree.kind_data(arg_id) {
                self.symbols.declare_js_simple_binding(
                    tree,
                    ident,
                    current,
                    SymbolFlags::FUNCTION_SCOPED_VAR | SymbolFlags::PARAMETER,
                    Excludes::PARAMETER,
                );
            } else {
                let saved = self.symbols.enter_formal_parameters(current);
                rest.visit_with(self);
                self.symbols.restore_context(saved);
                if !has_param_expr
                    && ecmascript::find_pattern_expression(tree, Some(arg_id)).is_some()
                {
                    has_param_expr = true;
                }
            }
        }
        self.symbols.export_state = Default::default();
        has_param_expr
    }

    /// Pre-sizes the scope table for larger functions to avoid rehashes.
    #[inline]
    fn reserve_function_bindings_counts(&mut self, param_count: usize, stmt_count: usize) {
        const RESERVE_BINDINGS_THRESHOLD: usize = 7;
        let estimate = param_count + stmt_count;
        if param_count > 3 || estimate > RESERVE_BINDINGS_THRESHOLD {
            self.symbols.reserve_bindings(self.current_scope, estimate);
        }
    }

    #[inline(never)]
    fn record_ts_default_identifier_reference(&mut self, ident: IdentifierReference) {
        self.symbols.add_identifier_reference(
            self.ast,
            ident,
            self.current_scope,
            self.default_reference_flags,
        );
    }

    /// Hot expression entry for normal read positions (`!has_checks`).
    /// Handles identifiers and common literals inline without touching `reference_flags`.
    #[inline(always)]
    fn visit_expr_inline<const IS_TS: bool>(&mut self, node_id: NodeId) {
        self.visit_expr_inline_data::<IS_TS>(self.ast.kind_data(node_id));
    }

    #[inline(always)]
    fn is_noop_leaf_expr(data: NodeKindData) -> bool {
        matches!(
            data,
            NodeKindData::Super(_)
                | NodeKindData::ThisExpression(_)
                | NodeKindData::StringLiteral(_)
                | NodeKindData::NumericLiteral(_)
                | NodeKindData::BigIntLiteral(_)
                | NodeKindData::BooleanLiteral(_)
                | NodeKindData::NullLiteral(_)
                | NodeKindData::RegExpLiteral(_)
        )
    }

    #[inline(always)]
    fn visit_expr_inline_data<const IS_TS: bool>(&mut self, data: NodeKindData) {
        match data {
            NodeKindData::IdentifierReference(ident) => {
                if !IS_TS {
                    self.symbols.add_js_identifier_reference(
                        self.ast,
                        ident,
                        self.current_scope,
                        ReferenceFlags::default(),
                    );
                } else {
                    self.record_ts_default_identifier_reference(ident);
                }
            }
            other if Self::is_noop_leaf_expr(other) => {}
            other => self.visit_expr_complex::<IS_TS>(other),
        }
    }

    /// Fast callee walker for `CallExpression`/`NewExpression`/`TaggedTemplateExpression`
    /// (`!has_checks`), unwrapping non-computed JS member chains inline.
    #[inline(always)]
    fn visit_callee_fast<const IS_TS: bool>(&mut self, node_id: NodeId) {
        let tree = self.ast;
        match tree.kind_data(node_id) {
            NodeKindData::IdentifierReference(ident) => {
                if !IS_TS {
                    self.symbols.add_js_identifier_reference(
                        tree,
                        ident,
                        self.current_scope,
                        ReferenceFlags::default(),
                    );
                } else {
                    self.record_ts_default_identifier_reference(ident);
                }
            }
            NodeKindData::MemberExpression(mut member) if !IS_TS => loop {
                if member.computed(tree) {
                    self.visit_expr_inline::<false>(member.object(tree).node_id());
                    self.visit_expr_inline::<false>(member.property(tree).node_id());
                    return;
                }
                match tree.kind_data(member.object(tree).node_id()) {
                    NodeKindData::MemberExpression(inner) => {
                        member = inner;
                    }
                    NodeKindData::IdentifierReference(ident) => {
                        self.symbols.add_js_identifier_reference(
                            tree,
                            ident,
                            self.current_scope,
                            ReferenceFlags::default(),
                        );
                        return;
                    }
                    NodeKindData::ThisExpression(_) | NodeKindData::Super(_) => return,
                    other => {
                        self.visit_expr_complex::<false>(other);
                        return;
                    }
                }
            },
            other if Self::is_noop_leaf_expr(other) => {}
            other => self.visit_expr_complex::<IS_TS>(other),
        }
    }

    /// Direct target walker for writes/updates/deletes (`!has_checks`).
    #[inline]
    fn visit_reference_target_fast<const IS_TS: bool, T>(
        &mut self,
        node: T,
        node_id: NodeId,
        flags: ReferenceFlags,
    ) where
        T: VisitWith<'a, Self>,
    {
        let data = self.ast.kind_data(node_id);
        self.visit_reference_target_fast_data::<IS_TS, T>(node, data, flags);
    }

    #[inline]
    fn visit_reference_target_fast_data<const IS_TS: bool, T>(
        &mut self,
        node: T,
        data: NodeKindData,
        flags: ReferenceFlags,
    ) where
        T: VisitWith<'a, Self>,
    {
        match data {
            NodeKindData::IdentifierReference(ident) => {
                if !IS_TS {
                    self.symbols.add_js_identifier_reference(
                        self.ast,
                        ident,
                        self.current_scope,
                        flags,
                    );
                } else {
                    self.symbols.add_identifier_reference(
                        self.ast,
                        ident,
                        self.current_scope,
                        flags,
                    );
                }
            }
            NodeKindData::MemberExpression(member) => {
                let object_flags = if !IS_TS {
                    ReferenceFlags::default()
                } else {
                    self.flags_with_space(flags.space)
                };
                self.visit_member_chain_fast::<IS_TS>(member, object_flags);
            }
            _ => {
                self.visit_with_reference_flags(node, flags);
            }
        }
    }

    /// Unwraps `a.b.c` member chains iteratively and skips non-computed keys (`!has_checks`).
    #[inline]
    fn visit_member_chain_fast<const IS_TS: bool>(
        &mut self,
        mut member: MemberExpression,
        object_flags: ReferenceFlags,
    ) {
        let tree = self.ast;
        loop {
            if member.computed(tree) {
                let object = member.object(tree);
                if IS_TS && object_flags != self.default_reference_flags {
                    self.visit_with_reference_flags(object, object_flags);
                } else {
                    self.visit_expr_inline::<IS_TS>(object.node_id());
                }
                self.visit_expr_inline::<IS_TS>(member.property(tree).node_id());
                return;
            }
            let object = member.object(tree);
            match tree.kind_data(object.node_id()) {
                NodeKindData::MemberExpression(inner) => {
                    member = inner;
                }
                NodeKindData::IdentifierReference(ident) => {
                    if !IS_TS {
                        self.symbols.add_js_identifier_reference(
                            tree,
                            ident,
                            self.current_scope,
                            ReferenceFlags::default(),
                        );
                    } else {
                        self.symbols.add_identifier_reference(
                            tree,
                            ident,
                            self.current_scope,
                            object_flags,
                        );
                    }
                    return;
                }
                NodeKindData::ThisExpression(_) | NodeKindData::Super(_) => return,
                other => {
                    if IS_TS && object_flags != self.default_reference_flags {
                        self.visit_with_reference_flags(object, object_flags);
                    } else {
                        self.visit_expr_complex::<IS_TS>(other);
                    }
                    return;
                }
            }
        }
    }

    /// Out-of-line expression walker for `!has_checks` using a single `match`
    /// and tail loops instead of generic `Visit` recursion.
    fn visit_expr_complex<const IS_TS: bool>(&mut self, mut data: NodeKindData) {
        let tree = self.ast;
        loop {
            match data {
                NodeKindData::IdentifierReference(ident) => {
                    if !IS_TS {
                        self.symbols.add_js_identifier_reference(
                            tree,
                            ident,
                            self.current_scope,
                            ReferenceFlags::default(),
                        );
                    } else {
                        self.symbols.add_identifier_reference(
                            tree,
                            ident,
                            self.current_scope,
                            self.default_reference_flags,
                        );
                    }
                    return;
                }
                NodeKindData::Super(_)
                | NodeKindData::ThisExpression(_)
                | NodeKindData::StringLiteral(_)
                | NodeKindData::NumericLiteral(_)
                | NodeKindData::BigIntLiteral(_)
                | NodeKindData::BooleanLiteral(_)
                | NodeKindData::NullLiteral(_)
                | NodeKindData::RegExpLiteral(_)
                | NodeKindData::MetaProperty(_)
                | NodeKindData::PrivateIdentifier(_) => return,
                NodeKindData::MemberExpression(mut member) => {
                    if !IS_TS {
                        loop {
                            if member.computed(tree) {
                                self.visit_expr_inline::<false>(member.object(tree).node_id());
                                data = tree.kind_data(member.property(tree).node_id());
                                break;
                            }
                            let obj_id = member.object(tree).node_id();
                            match tree.kind_data(obj_id) {
                                NodeKindData::MemberExpression(inner) => {
                                    member = inner;
                                }
                                NodeKindData::IdentifierReference(ident) => {
                                    self.symbols.add_js_identifier_reference(
                                        tree,
                                        ident,
                                        self.current_scope,
                                        ReferenceFlags::default(),
                                    );
                                    return;
                                }
                                NodeKindData::ThisExpression(_) | NodeKindData::Super(_) => return,
                                other => {
                                    data = other;
                                    break;
                                }
                            }
                        }
                    } else {
                        let object_flags =
                            self.flags_with_space(self.default_reference_flags.space);
                        self.visit_member_chain_fast::<true>(member, object_flags);
                        return;
                    }
                }
                NodeKindData::CallExpression(call) => {
                    let mut args = call.arguments(tree).iter();
                    if let Some(last) = args.next_back() {
                        self.visit_callee_fast::<IS_TS>(call.callee(tree).node_id());
                        if IS_TS {
                            call.type_arguments(tree).visit_with(self);
                        }
                        for arg in args {
                            let arg = tree.get_node_in_sub_range(arg);
                            self.visit_expr_inline::<IS_TS>(arg.node_id());
                        }
                        let last_data = tree.kind_data(tree.get_node_in_sub_range(last).node_id());
                        if Self::is_noop_leaf_expr(last_data) {
                            return;
                        }
                        data = last_data;
                    } else if IS_TS && let Some(type_args) = call.type_arguments(tree) {
                        self.visit_callee_fast::<IS_TS>(call.callee(tree).node_id());
                        type_args.visit_with(self);
                        return;
                    } else {
                        data = tree.kind_data(call.callee(tree).node_id());
                    }
                }
                NodeKindData::BinaryExpression(bin) => {
                    let right = tree.kind_data(bin.right(tree).node_id());
                    if Self::is_noop_leaf_expr(right) {
                        data = tree.kind_data(bin.left(tree).node_id());
                    } else {
                        self.visit_expr_inline::<IS_TS>(bin.left(tree).node_id());
                        data = right;
                    }
                }
                NodeKindData::LogicalExpression(log) => {
                    let right = tree.kind_data(log.right(tree).node_id());
                    if Self::is_noop_leaf_expr(right) {
                        data = tree.kind_data(log.left(tree).node_id());
                    } else {
                        self.visit_expr_inline::<IS_TS>(log.left(tree).node_id());
                        data = right;
                    }
                }
                NodeKindData::AssignmentExpression(assign) => {
                    let read = assign.operator(tree) != AssignmentOperator::Assign;
                    let flags = self.assignment_reference_flags_fast::<IS_TS>(read);
                    let left = assign.left(tree);
                    self.visit_reference_target_fast::<IS_TS, _>(left, left.node_id(), flags);
                    let right = tree.kind_data(assign.right(tree).node_id());
                    if Self::is_noop_leaf_expr(right) {
                        return;
                    }
                    data = right;
                }
                NodeKindData::UnaryExpression(unary) => {
                    let arg = unary.argument(tree);
                    if unary.operator(tree) == UnaryOperator::Delete {
                        let flags = if !IS_TS {
                            ReferenceFlags::default().no_access()
                        } else {
                            self.default_reference_flags.no_access()
                        };
                        self.visit_reference_target_fast::<IS_TS, _>(arg, arg.node_id(), flags);
                        return;
                    }
                    data = tree.kind_data(arg.node_id());
                }
                NodeKindData::UpdateExpression(update) => {
                    let flags = self.assignment_reference_flags_fast::<IS_TS>(true);
                    let arg = update.argument(tree);
                    self.visit_reference_target_fast::<IS_TS, _>(arg, arg.node_id(), flags);
                    return;
                }
                NodeKindData::ConditionalExpression(cond) => {
                    self.visit_expr_inline::<IS_TS>(cond.test(tree).node_id());
                    self.visit_expr_inline::<IS_TS>(cond.consequent(tree).node_id());
                    data = tree.kind_data(cond.alternate(tree).node_id());
                }
                NodeKindData::ParenthesizedExpression(paren) => {
                    data = tree.kind_data(paren.expression(tree).node_id());
                }
                NodeKindData::ChainExpression(chain) => {
                    data = tree.kind_data(chain.expression(tree).node_id());
                }
                NodeKindData::SpreadElement(spread) => {
                    data = tree.kind_data(spread.argument(tree).node_id());
                }
                NodeKindData::ArrayExpression(arr) => {
                    let mut elems = arr.elements(tree).iter();
                    if let Some(last) = elems.next_back() {
                        for elem in elems {
                            if let Some(elem) = tree.get_node_in_sub_range(elem) {
                                self.visit_expr_inline::<IS_TS>(elem.node_id());
                            }
                        }
                        if let Some(last) = tree.get_node_in_sub_range(last) {
                            data = tree.kind_data(last.node_id());
                            continue;
                        }
                    }
                    return;
                }
                NodeKindData::ObjectExpression(obj) => {
                    if IS_TS {
                        self.path.push(obj.node_id());
                    }
                    let mut props = obj.properties(tree).iter();
                    let tail = if !IS_TS { props.next_back() } else { None };
                    for prop in props {
                        let prop = tree.get_node_in_sub_range(prop);
                        match tree.object_property_kind_data(prop) {
                            ObjectPropertyKindData::ObjectProperty(prop) => {
                                if prop.computed(tree) {
                                    self.visit_expr_inline::<IS_TS>(prop.key(tree).node_id());
                                }
                                self.visit_expr_inline::<IS_TS>(prop.value(tree).node_id());
                            }
                            ObjectPropertyKindData::SpreadElement(spread) => {
                                self.visit_expr_inline::<IS_TS>(spread.argument(tree).node_id());
                            }
                        }
                    }
                    if let Some(last) = tail {
                        let prop = tree.get_node_in_sub_range(last);
                        match tree.object_property_kind_data(prop) {
                            ObjectPropertyKindData::ObjectProperty(prop) => {
                                if prop.computed(tree) {
                                    self.visit_expr_inline::<false>(prop.key(tree).node_id());
                                }
                                data = tree.kind_data(prop.value(tree).node_id());
                            }
                            ObjectPropertyKindData::SpreadElement(spread) => {
                                data = tree.kind_data(spread.argument(tree).node_id());
                            }
                        }
                    } else {
                        if IS_TS {
                            let current = self.path.pop();
                            debug_assert_eq!(current, Some(obj.node_id()));
                        }
                        return;
                    }
                }
                NodeKindData::NewExpression(new_expr) => {
                    let mut args = new_expr.arguments(tree).iter();
                    if let Some(last) = args.next_back() {
                        self.visit_callee_fast::<IS_TS>(new_expr.callee(tree).node_id());
                        if IS_TS {
                            new_expr.type_arguments(tree).visit_with(self);
                        }
                        for arg in args {
                            let arg = tree.get_node_in_sub_range(arg);
                            self.visit_expr_inline::<IS_TS>(arg.node_id());
                        }
                        let last_data = tree.kind_data(tree.get_node_in_sub_range(last).node_id());
                        if Self::is_noop_leaf_expr(last_data) {
                            return;
                        }
                        data = last_data;
                    } else if IS_TS && let Some(type_args) = new_expr.type_arguments(tree) {
                        self.visit_callee_fast::<IS_TS>(new_expr.callee(tree).node_id());
                        type_args.visit_with(self);
                        return;
                    } else {
                        data = tree.kind_data(new_expr.callee(tree).node_id());
                    }
                }
                NodeKindData::SequenceExpression(seq) => {
                    let mut exprs = seq.expressions(tree).iter();
                    if let Some(last) = exprs.next_back() {
                        for expr in exprs {
                            let expr = tree.get_node_in_sub_range(expr);
                            self.visit_expr_inline::<IS_TS>(expr.node_id());
                        }
                        data = tree.kind_data(tree.get_node_in_sub_range(last).node_id());
                    } else {
                        return;
                    }
                }
                NodeKindData::TemplateLiteral(tpl) => {
                    let mut exprs = tpl.expressions(tree).iter();
                    if let Some(last) = exprs.next_back() {
                        for expr in exprs {
                            let expr = tree.get_node_in_sub_range(expr);
                            self.visit_expr_inline::<IS_TS>(expr.node_id());
                        }
                        data = tree.kind_data(tree.get_node_in_sub_range(last).node_id());
                    } else {
                        return;
                    }
                }
                NodeKindData::TaggedTemplateExpression(tagged) => {
                    let mut exprs = tagged.quasi(tree).expressions(tree).iter();
                    if let Some(last) = exprs.next_back() {
                        self.visit_expr_inline::<IS_TS>(tagged.tag(tree).node_id());
                        if IS_TS {
                            tagged.type_arguments(tree).visit_with(self);
                        }
                        for expr in exprs {
                            let expr = tree.get_node_in_sub_range(expr);
                            self.visit_expr_inline::<IS_TS>(expr.node_id());
                        }
                        data = tree.kind_data(tree.get_node_in_sub_range(last).node_id());
                    } else if IS_TS && let Some(type_args) = tagged.type_arguments(tree) {
                        self.visit_expr_inline::<IS_TS>(tagged.tag(tree).node_id());
                        type_args.visit_with(self);
                        return;
                    } else {
                        data = tree.kind_data(tagged.tag(tree).node_id());
                    }
                }
                NodeKindData::AwaitExpression(expr) => {
                    data = tree.kind_data(expr.argument(tree).node_id());
                }
                NodeKindData::YieldExpression(expr) => {
                    let Some(arg) = expr.argument(tree) else {
                        return;
                    };
                    data = tree.kind_data(arg.node_id());
                }
                NodeKindData::ArrowFunctionExpression(arrow) => {
                    if !IS_TS {
                        self.visit_arrow_function_expression_js_fast(arrow);
                    } else {
                        self.visit_arrow_function_expression(arrow);
                    }
                    return;
                }
                NodeKindData::Function(func) => {
                    if !IS_TS {
                        self.visit_function_js_fast(func);
                    } else {
                        self.visit_function(func);
                    }
                    return;
                }
                NodeKindData::Class(class) => {
                    self.visit_class(class);
                    return;
                }
                NodeKindData::ImportExpression(imp) => {
                    if IS_TS {
                        self.take_reference_flags();
                    }
                    if let Some(options) = imp.options(tree) {
                        self.visit_expr_inline::<IS_TS>(imp.source(tree).node_id());
                        data = tree.kind_data(options.node_id());
                    } else {
                        data = tree.kind_data(imp.source(tree).node_id());
                    }
                }
                NodeKindData::JsxElement(el) => {
                    self.visit_jsx_element_fast::<IS_TS>(el);
                    return;
                }
                NodeKindData::JsxFragment(fr) => {
                    self.visit_jsx_fragment_fast::<IS_TS>(fr);
                    return;
                }
                NodeKindData::TsAsExpression(node) if IS_TS => {
                    self.visit_ts_as_expression(node);
                    return;
                }
                NodeKindData::TsSatisfiesExpression(node) if IS_TS => {
                    self.visit_ts_satisfies_expression(node);
                    return;
                }
                NodeKindData::TsTypeAssertion(node) if IS_TS => {
                    self.visit_ts_type_assertion(node);
                    return;
                }
                NodeKindData::TsNonNullExpression(node) if IS_TS => {
                    self.visit_ts_non_null_expression(node);
                    return;
                }
                NodeKindData::TsInstantiationExpression(node) if IS_TS => {
                    node.visit_with(self);
                    return;
                }
                other => {
                    debug_assert!(
                        false,
                        "unhandled node kind in visit_expr_complex: {:?}",
                        other
                    );
                    if IS_TS {
                        self.take_reference_flags();
                    }
                    return;
                }
            }
        }
    }

    /// Direct JSX walker for `!has_checks` (covers both JSX and TSX), skipping
    /// wrapper nodes (`JsxAttributeItem`, `JsxExpressionContainer`, `JsxText`).
    fn visit_jsx_element_fast<const IS_TS: bool>(&mut self, node: JsxElement) {
        let tree = self.ast;
        let current = self.current_scope;
        self.symbols
            .record_jsx_usage(node.node_id(), current, false);
        let opening = node.opening_element(tree);
        if IS_TS {
            self.path.push(opening.node_id());
        }
        self.symbols
            .add_jsx_opening_element_reference(tree, opening, current);
        if IS_TS {
            opening.type_arguments(tree).visit_with(self);
        }
        for attr in opening.attributes(tree).iter() {
            let attr = tree.get_node_in_sub_range(attr);
            match tree.jsx_attribute_item_data(attr) {
                JsxAttributeItemData::JsxAttribute(attr) => {
                    if let Some(value) = attr.value(tree) {
                        match tree.jsx_attribute_value_data(value) {
                            JsxAttributeValueData::StringLiteral(_) => {}
                            JsxAttributeValueData::JsxExpressionContainer(container) => {
                                if let JsxExpressionData::Expr(expr) =
                                    tree.jsx_expression_data(container.expression(tree))
                                {
                                    self.visit_expr_inline::<IS_TS>(expr.node_id());
                                }
                            }
                            JsxAttributeValueData::JsxElement(el) => {
                                self.visit_jsx_element_fast::<IS_TS>(el);
                            }
                            JsxAttributeValueData::JsxFragment(fr) => {
                                self.visit_jsx_fragment_fast::<IS_TS>(fr);
                            }
                        }
                    }
                }
                JsxAttributeItemData::JsxSpreadAttribute(spread) => {
                    self.visit_expr_inline::<IS_TS>(spread.argument(tree).node_id());
                }
            }
        }
        if IS_TS {
            let popped = self.path.pop();
            debug_assert_eq!(popped, Some(opening.node_id()));
        }
        self.visit_jsx_children_fast::<IS_TS>(node.children(tree));
        if let Some(closing) = node.closing_element(tree) {
            self.symbols
                .add_jsx_closing_element_reference(tree, closing, current);
        }
    }

    fn visit_jsx_fragment_fast<const IS_TS: bool>(&mut self, node: JsxFragment) {
        let tree = self.ast;
        self.symbols
            .record_jsx_usage(node.node_id(), self.current_scope, true);
        self.visit_jsx_children_fast::<IS_TS>(node.children(tree));
    }

    fn visit_jsx_children_fast<const IS_TS: bool>(&mut self, children: SubRange<JsxChild>) {
        let tree = self.ast;
        for child in children.iter() {
            let child = tree.get_node_in_sub_range(child);
            match tree.jsx_child_data(child) {
                JsxChildData::JsxText(_) => {}
                JsxChildData::JsxExpressionContainer(container) => {
                    if let JsxExpressionData::Expr(expr) =
                        tree.jsx_expression_data(container.expression(tree))
                    {
                        self.visit_expr_inline::<IS_TS>(expr.node_id());
                    }
                }
                JsxChildData::JsxSpreadChild(spread) => {
                    self.visit_expr_inline::<IS_TS>(spread.expression(tree).node_id());
                }
                JsxChildData::JsxElement(el) => self.visit_jsx_element_fast::<IS_TS>(el),
                JsxChildData::JsxFragment(fr) => self.visit_jsx_fragment_fast::<IS_TS>(fr),
            }
        }
    }

    /// Statement-list walker for `!has_checks`, handling common flat statements
    /// inline so they skip the `visit_stmt_fast_data` call overhead.
    fn visit_stmt_list_fast<const IS_TS: bool>(&mut self, stmts: SubRange<Stmt>) {
        let tree = self.ast;
        for stmt in stmts.iter() {
            let stmt = tree.get_node_in_sub_range(stmt);
            match tree.kind_data(stmt.node_id()) {
                NodeKindData::ExpressionStatement(expr_stmt) => {
                    self.visit_expr_inline::<IS_TS>(expr_stmt.expression(tree).node_id());
                }
                NodeKindData::VariableDeclaration(decl) => {
                    if !IS_TS {
                        self.visit_variable_declaration_js_fast(decl);
                    } else {
                        self.visit_variable_declaration(decl);
                    }
                }
                NodeKindData::ReturnStatement(ret) => {
                    if let Some(arg) = ret.argument(tree) {
                        self.visit_expr_inline::<IS_TS>(arg.node_id());
                    }
                }
                NodeKindData::BreakStatement(_)
                | NodeKindData::ContinueStatement(_)
                | NodeKindData::EmptyStatement(_)
                | NodeKindData::DebuggerStatement(_) => {}
                other => self.visit_stmt_fast_data::<IS_TS>(stmt, other),
            }
        }
    }

    #[inline(always)]
    fn visit_block_statement_fast<const IS_TS: bool>(&mut self, block: BlockStatement) {
        let saved_scope = self.push_block_scope_fast::<IS_TS>(block.node_id());
        if IS_TS {
            self.path.push(block.node_id());
        }
        self.visit_stmt_list_fast::<IS_TS>(block.body(self.ast));
        self.current_scope = saved_scope;
        if IS_TS {
            let current = self.path.pop();
            debug_assert_eq!(current, Some(block.node_id()));
        }
    }

    /// Out-of-line statement walker for `!has_checks` using a single `match`
    /// and tail loops to avoid generic `Visit` dispatch overhead.
    #[inline(always)]
    fn visit_stmt_fast<const IS_TS: bool>(&mut self, node: Stmt) {
        self.visit_stmt_fast_data::<IS_TS>(node, self.ast.kind_data(node.node_id()));
    }

    fn visit_stmt_fast_data<const IS_TS: bool>(&mut self, mut node: Stmt, mut data: NodeKindData) {
        let tree = self.ast;
        loop {
            match data {
                NodeKindData::ExpressionStatement(stmt) => {
                    self.visit_expr_inline::<IS_TS>(stmt.expression(tree).node_id());
                    return;
                }
                NodeKindData::VariableDeclaration(decl) => {
                    if !IS_TS {
                        self.visit_variable_declaration_js_fast(decl);
                    } else {
                        self.visit_variable_declaration(decl);
                    }
                    return;
                }
                NodeKindData::BlockStatement(block) => {
                    self.visit_block_statement_fast::<IS_TS>(block);
                    return;
                }
                NodeKindData::ReturnStatement(ret) => {
                    if let Some(arg) = ret.argument(tree) {
                        self.visit_expr_inline::<IS_TS>(arg.node_id());
                    }
                    return;
                }
                NodeKindData::IfStatement(mut if_stmt) => loop {
                    self.visit_expr_inline::<IS_TS>(if_stmt.test(tree).node_id());
                    let consequent = if_stmt.consequent(tree);
                    match tree.kind_data(consequent.node_id()) {
                        NodeKindData::BlockStatement(block) => {
                            self.visit_block_statement_fast::<IS_TS>(block);
                        }
                        NodeKindData::ReturnStatement(ret) => {
                            if let Some(arg) = ret.argument(tree) {
                                self.visit_expr_inline::<IS_TS>(arg.node_id());
                            }
                        }
                        NodeKindData::ExpressionStatement(expr_stmt) => {
                            self.visit_expr_inline::<IS_TS>(expr_stmt.expression(tree).node_id());
                        }
                        NodeKindData::BreakStatement(_)
                        | NodeKindData::ContinueStatement(_)
                        | NodeKindData::EmptyStatement(_) => {}
                        NodeKindData::Function(func) => {
                            let prev = self.annex_b_if_function.replace(consequent.node_id());
                            self.visit_function(func);
                            self.annex_b_if_function = prev;
                        }
                        other => self.visit_stmt_fast_data::<IS_TS>(consequent, other),
                    }
                    let Some(alternate) = if_stmt.alternate(tree) else {
                        return;
                    };
                    match tree.kind_data(alternate.node_id()) {
                        NodeKindData::IfStatement(next_if) => {
                            if_stmt = next_if;
                        }
                        NodeKindData::Function(func) => {
                            let prev = self.annex_b_if_function.replace(alternate.node_id());
                            self.visit_function(func);
                            self.annex_b_if_function = prev;
                            return;
                        }
                        other => {
                            node = alternate;
                            data = other;
                            break;
                        }
                    }
                },
                NodeKindData::Function(func) => {
                    if !IS_TS {
                        self.visit_function_js_fast(func);
                    } else {
                        self.visit_function(func);
                    }
                    return;
                }
                NodeKindData::ForStatement(for_stmt) => {
                    let saved_scope = self.push_block_scope_fast::<IS_TS>(for_stmt.node_id());
                    if IS_TS {
                        self.path.push(for_stmt.node_id());
                    }
                    if let Some(init) = for_stmt.init(tree) {
                        match tree.kind_data(init.node_id()) {
                            NodeKindData::VariableDeclaration(decl) => {
                                if !IS_TS {
                                    self.visit_variable_declaration_js_fast(decl);
                                } else {
                                    self.visit_variable_declaration(decl);
                                }
                            }
                            other => self.visit_expr_inline_data::<IS_TS>(other),
                        }
                    }
                    if let Some(test) = for_stmt.test(tree) {
                        self.visit_expr_inline::<IS_TS>(test.node_id());
                    }
                    if let Some(update) = for_stmt.update(tree) {
                        self.visit_expr_inline::<IS_TS>(update.node_id());
                    }
                    let body = for_stmt.body(tree);
                    match tree.kind_data(body.node_id()) {
                        NodeKindData::BlockStatement(block) => {
                            self.visit_block_statement_fast::<IS_TS>(block);
                        }
                        other => self.visit_stmt_fast_data::<IS_TS>(body, other),
                    }
                    self.current_scope = saved_scope;
                    if IS_TS {
                        let current = self.path.pop();
                        debug_assert_eq!(current, Some(for_stmt.node_id()));
                    }
                    return;
                }
                NodeKindData::ForInStatement(for_in) => {
                    let saved_scope = self.push_block_scope_fast::<IS_TS>(for_in.node_id());
                    if IS_TS {
                        self.path.push(for_in.node_id());
                    }
                    let left = for_in.left(tree);
                    match tree.kind_data(left.node_id()) {
                        NodeKindData::VariableDeclaration(decl) => {
                            if !IS_TS {
                                self.visit_variable_declaration_js_fast(decl);
                            } else {
                                self.visit_variable_declaration(decl);
                            }
                        }
                        other => {
                            let flags = self.assignment_reference_flags_fast::<IS_TS>(false);
                            self.visit_reference_target_fast_data::<IS_TS, _>(left, other, flags);
                        }
                    }
                    self.visit_expr_inline::<IS_TS>(for_in.right(tree).node_id());
                    let body = for_in.body(tree);
                    match tree.kind_data(body.node_id()) {
                        NodeKindData::BlockStatement(block) => {
                            self.visit_block_statement_fast::<IS_TS>(block);
                        }
                        other => self.visit_stmt_fast_data::<IS_TS>(body, other),
                    }
                    self.current_scope = saved_scope;
                    if IS_TS {
                        let current = self.path.pop();
                        debug_assert_eq!(current, Some(for_in.node_id()));
                    }
                    return;
                }
                NodeKindData::ForOfStatement(for_of) => {
                    let saved_scope = self.push_block_scope_fast::<IS_TS>(for_of.node_id());
                    if IS_TS {
                        self.path.push(for_of.node_id());
                    }
                    let left = for_of.left(tree);
                    match tree.kind_data(left.node_id()) {
                        NodeKindData::VariableDeclaration(decl) => {
                            if !IS_TS {
                                self.visit_variable_declaration_js_fast(decl);
                            } else {
                                self.visit_variable_declaration(decl);
                            }
                        }
                        other => {
                            let flags = self.assignment_reference_flags_fast::<IS_TS>(false);
                            self.visit_reference_target_fast_data::<IS_TS, _>(left, other, flags);
                        }
                    }
                    self.visit_expr_inline::<IS_TS>(for_of.right(tree).node_id());
                    let body = for_of.body(tree);
                    match tree.kind_data(body.node_id()) {
                        NodeKindData::BlockStatement(block) => {
                            self.visit_block_statement_fast::<IS_TS>(block);
                        }
                        other => self.visit_stmt_fast_data::<IS_TS>(body, other),
                    }
                    self.current_scope = saved_scope;
                    if IS_TS {
                        let current = self.path.pop();
                        debug_assert_eq!(current, Some(for_of.node_id()));
                    }
                    return;
                }
                NodeKindData::WhileStatement(while_stmt) => {
                    self.visit_expr_inline::<IS_TS>(while_stmt.test(tree).node_id());
                    node = while_stmt.body(tree);
                    data = tree.kind_data(node.node_id());
                }
                NodeKindData::DoWhileStatement(do_stmt) => {
                    self.visit_stmt_fast::<IS_TS>(do_stmt.body(tree));
                    self.visit_expr_inline::<IS_TS>(do_stmt.test(tree).node_id());
                    return;
                }
                NodeKindData::SwitchStatement(switch_stmt) => {
                    if IS_TS {
                        self.path.push(switch_stmt.node_id());
                    }
                    self.visit_expr_inline::<IS_TS>(switch_stmt.discriminant(tree).node_id());
                    let cases = switch_stmt.cases(tree);
                    if !cases.is_empty() {
                        let saved_scope =
                            self.push_block_scope_fast::<IS_TS>(switch_stmt.node_id());
                        for case in cases.iter() {
                            let case = tree.get_node_in_sub_range(case);
                            if let Some(test) = case.test(tree) {
                                self.visit_expr_inline::<IS_TS>(test.node_id());
                            }
                            self.visit_stmt_list_fast::<IS_TS>(case.consequent(tree));
                        }
                        self.current_scope = saved_scope;
                    }
                    if IS_TS {
                        let current = self.path.pop();
                        debug_assert_eq!(current, Some(switch_stmt.node_id()));
                    }
                    return;
                }
                NodeKindData::TryStatement(try_stmt) => {
                    self.visit_block_statement_fast::<IS_TS>(try_stmt.block(tree));
                    if let Some(handler) = try_stmt.handler(tree) {
                        if !IS_TS {
                            self.visit_catch_clause_js_fast(handler);
                        } else {
                            self.visit_catch_clause(handler);
                        }
                    }
                    if let Some(finalizer) = try_stmt.finalizer(tree) {
                        self.visit_block_statement_fast::<IS_TS>(finalizer);
                    }
                    return;
                }
                NodeKindData::ThrowStatement(throw_stmt) => {
                    self.visit_expr_inline::<IS_TS>(throw_stmt.argument(tree).node_id());
                    return;
                }
                NodeKindData::LabeledStatement(labeled) => {
                    node = labeled.body(tree);
                    data = tree.kind_data(node.node_id());
                }
                NodeKindData::BreakStatement(_)
                | NodeKindData::ContinueStatement(_)
                | NodeKindData::EmptyStatement(_)
                | NodeKindData::DebuggerStatement(_) => return,
                _ => {
                    node.visit_children_with(self);
                    return;
                }
            }
        }
    }

    /// Pure-JS fast path (`!has_checks && !is_ts`): bind plain variable identifiers directly.
    fn visit_variable_declaration_js_fast(&mut self, node: VariableDeclaration) {
        let tree = self.ast;
        let current_scope = self.current_scope;
        let export_state = self.symbols.export_state;
        let (base_flags, excludes, target, is_hoisting) = match node.kind(tree) {
            VariableKind::Var => {
                let target = self.scope.get(current_scope).hoist_target;
                let mut excludes = Excludes::FUNCTION_SCOPED_VAR;
                if !tree.is_module() || self.scope.get(target).kind != ScopeKind::Module {
                    excludes.remove(SymbolFlags::FUNCTION);
                }
                (
                    SymbolFlags::FUNCTION_SCOPED_VAR,
                    excludes,
                    target,
                    current_scope != target,
                )
            }
            VariableKind::Const | VariableKind::Using | VariableKind::AwaitUsing => (
                SymbolFlags::BLOCK_SCOPED_VAR | SymbolFlags::CONST_VAR,
                Excludes::BLOCK_SCOPED_VAR,
                current_scope,
                false,
            ),
            VariableKind::Let => (
                SymbolFlags::BLOCK_SCOPED_VAR,
                Excludes::BLOCK_SCOPED_VAR,
                current_scope,
                false,
            ),
        };
        let mut simple_flags = base_flags;
        if export_state != ExportState::None {
            simple_flags.insert(SymbolFlags::EXPORTED);
            if export_state == ExportState::Default {
                simple_flags.insert(SymbolFlags::IS_DEFAULT);
            }
        }
        for declarator in node.declarators(tree).iter() {
            let declarator = tree.get_node_in_sub_range(declarator);
            debug_assert!(declarator.type_annotation(tree).is_none());
            let id = declarator.id(tree);
            if let NodeKindData::BindingIdentifier(ident) = tree.kind_data(id.node_id()) {
                let decl_id = self.symbols.declare_js_simple_binding(
                    tree,
                    ident,
                    target,
                    simple_flags,
                    excludes,
                );
                if is_hoisting {
                    self.symbols.record_hoisting_var(
                        tree,
                        ident.name(tree),
                        decl_id,
                        &self.scope,
                        current_scope,
                    );
                }
            } else {
                let saved = self
                    .symbols
                    .enter_js_pattern_binding(base_flags, excludes, target);
                id.visit_with(self);
                self.symbols.restore_context(saved);
            }
            if let Some(init) = declarator.init(tree) {
                self.visit_expr_inline::<false>(init.node_id());
            }
        }
    }

    /// Pure-JS fast path (`!has_checks && !is_ts`): bind simple catch params directly.
    fn visit_catch_clause_js_fast(&mut self, node: CatchClause) {
        let tree = self.ast;
        let saved_scope = self.push_block_scope_fast::<false>(node.node_id());
        let current = self.current_scope;
        let shares_scope = if let Some(param) = node.param(tree) {
            let param_id = param.node_id();
            if let NodeKindData::BindingIdentifier(ident) = tree.kind_data(param_id) {
                self.symbols.declare_js_simple_binding(
                    tree,
                    ident,
                    current,
                    SymbolFlags::FUNCTION_SCOPED_VAR | SymbolFlags::CATCH_VAR,
                    Excludes::CATCH_VAR,
                );
                true
            } else {
                let saved = self.symbols.enter_catch_clause(current);
                param.visit_with(self);
                self.symbols.restore_context(saved);
                ecmascript::find_pattern_expression(tree, Some(param_id)).is_none()
            }
        } else {
            true
        };
        let body = node.body(tree);
        if shares_scope {
            self.visit_stmt_list_fast::<false>(body.body(tree));
        } else {
            self.visit_block_statement_fast::<false>(body);
        }
        self.current_scope = saved_scope;
    }

    /// Pure-JS fast path (`!has_checks && !is_ts`): bind functions directly without
    /// saving/restoring binder context.
    fn visit_function_js_fast(&mut self, node: Function) {
        let tree = self.ast;
        let is_declaration = node.function_type(tree) == FunctionType::FunctionDeclaration;
        let id = node.id(tree);
        if is_declaration && (id.is_none() || self.annex_b_if_function == Some(node.node_id())) {
            self.visit_function_slow(node);
            return;
        }
        let saved_scope = self.current_scope;
        let body = node.body(tree);
        let enclosing = self.scope.get(saved_scope);
        let strict = enclosing.flags.contains(ScopeFlags::STRICT);
        let flags = if strict || self.has_retroactive_use_strict(body) {
            ScopeFlags::STRICT | ScopeFlags::ARGUMENTS_BARRIER
        } else {
            ScopeFlags::ARGUMENTS_BARRIER
        };
        self.push_function_scope_js(node.node_id(), flags);
        if is_declaration {
            let ident = id.expect("checked above");
            let ordinary = !node.generator(tree) && !node.r#async(tree);
            let target_kind = enclosing.kind;
            let annex_b_block_function = target_kind == ScopeKind::Block && !strict && ordinary;
            if annex_b_block_function {
                self.symbols.record_annex_b_function(ident, saved_scope);
            }
            let hoist_scope = target_kind.is_hoist_target() && target_kind != ScopeKind::Module;
            let export_state = self.symbols.export_state;
            let mut decl_flags = SymbolFlags::FUNCTION | SymbolFlags::FUNCTION_IMPLEMENTATION;
            if !ordinary {
                decl_flags.insert(SymbolFlags::NON_ANNEX_B_FUNCTION);
            }
            if export_state != ExportState::None {
                decl_flags.insert(SymbolFlags::EXPORTED);
                if export_state == ExportState::Default {
                    decl_flags.insert(SymbolFlags::IS_DEFAULT);
                }
            }
            let mut excludes = Excludes::FUNCTION | SymbolFlags::CLASS;
            excludes.set(SymbolFlags::FUNCTION_SCOPED_VAR, !hoist_scope);
            excludes.set(
                SymbolFlags::FUNCTION_IMPLEMENTATION,
                !hoist_scope && !annex_b_block_function,
            );
            excludes.set(SymbolFlags::NON_ANNEX_B_FUNCTION, annex_b_block_function);
            self.symbols
                .declare_js_simple_binding(tree, ident, saved_scope, decl_flags, excludes);
        }
        let params = node.params(tree);
        let param_items = params.items(tree);
        let body_stmts = body.body(tree);
        self.reserve_function_bindings_counts(param_items.len(), body_stmts.len());
        if !is_declaration && let Some(ident) = id {
            let mut decl_flags = SymbolFlags::FUNCTION
                | SymbolFlags::FUNCTION_IMPLEMENTATION
                | SymbolFlags::FUNCTION_EXPRESSION;
            if node.generator(tree) || node.r#async(tree) {
                decl_flags.insert(SymbolFlags::NON_ANNEX_B_FUNCTION);
            }
            self.symbols
                .declare_js_internal_binding(tree, ident, self.current_scope, decl_flags);
        }
        let saved_export = self.symbols.enter_arrow_function_expression();
        let has_param_expr = self.visit_formal_parameters_js_fast(param_items, params.rest(tree));
        self.visit_function_body_js_fast(body, body_stmts, has_param_expr);
        self.symbols.exit_arrow_function_expression(saved_export);
        self.current_scope = saved_scope;
    }

    fn visit_function_slow(&mut self, node: Function) {
        let tree = self.ast;
        let saved_scope = self.current_scope;
        let is_declaration = node.function_type(tree) == FunctionType::FunctionDeclaration;
        let annex_b_if_body = self.annex_b_if_function == Some(node.node_id()) && is_declaration;
        let body = node.body(tree);
        let enclosing = self.scope.get(saved_scope);
        let flags = if enclosing.flags.contains(ScopeFlags::STRICT)
            || self.has_retroactive_use_strict(body)
        {
            ScopeFlags::STRICT
        } else {
            ScopeFlags::empty()
        };
        self.push_function_scope(node.node_id(), flags);
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        let saved_ctx = {
            let builder = &mut *self;
            builder.symbols.enter_function(
                builder.ast,
                node,
                &builder.scope,
                builder.current_scope,
                annex_b_if_body,
            )
        };
        node.id(tree).visit_with(self);
        if self.is_ts {
            node.type_parameters(tree).visit_with(self);
            node.this_param(tree).visit_with(self);
        }
        let params = node.params(tree);
        let has_param_expr = if !self.has_checks && !self.is_ts {
            self.visit_formal_parameters_js_fast(params.items(tree), params.rest(tree))
        } else {
            params.visit_with(self);
            (!params.items(tree).is_empty() || params.rest(tree).is_some())
                && ecmascript::find_parameter_expression(tree, params).is_some()
        };
        if self.is_ts
            && let Some(return_type) = node.return_type(tree)
        {
            let prev = self.ts_return_annotation.replace(return_type.node_id());
            return_type.visit_with(self);
            self.ts_return_annotation = prev;
        }
        self.visit_function_body_with_params(body, has_param_expr);
        self.symbols.restore_context(saved_ctx);
        self.leave_node(NodeKindData::Function(node));
        self.leave_ts_container(node.node_id());
        self.current_scope = saved_scope;
    }

    /// Pure-JS fast path (`!has_checks && !is_ts`): direct params + inline expression body.
    fn visit_arrow_function_expression_js_fast(&mut self, node: ArrowFunctionExpression) {
        let tree = self.ast;
        let saved_scope = self.current_scope;
        let body_node = node.body(tree);
        let body_data = tree.kind_data(body_node.node_id());
        let function_body = match body_data {
            NodeKindData::FunctionBody(body) => Some(body),
            _ => None,
        };
        let parent_strict = self
            .scope
            .get(saved_scope)
            .flags
            .contains(ScopeFlags::STRICT);
        let flags = if parent_strict
            || function_body.is_some_and(|body| self.has_retroactive_use_strict(body))
        {
            ScopeFlags::STRICT
        } else {
            ScopeFlags::empty()
        };
        self.push_function_scope_js(node.node_id(), flags);
        let export_state = self.symbols.enter_arrow_function_expression();
        let params = node.params(tree);
        let param_items = params.items(tree);
        if let Some(body) = function_body {
            let body_stmts = body.body(tree);
            self.reserve_function_bindings_counts(param_items.len(), body_stmts.len());
            let has_param_expr =
                self.visit_formal_parameters_js_fast(param_items, params.rest(tree));
            self.visit_function_body_js_fast(body, body_stmts, has_param_expr);
        } else {
            self.visit_formal_parameters_js_fast(param_items, params.rest(tree));
            self.visit_expr_inline_data::<false>(body_data);
        }
        self.symbols.exit_arrow_function_expression(export_state);
        self.current_scope = saved_scope;
    }
}

impl<'a> Visit<'a> for SemanticBuilder<'_, 'a> {
    const VISIT_TS_TYPES: bool = true;

    #[inline(always)]
    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    #[inline(always)]
    fn enter_node(&mut self, node: NodeKindData) {
        if self.has_checks {
            self.path.push(node.node_id());
        }
        self.reference_flags = self.default_reference_flags;
    }

    #[inline(always)]
    fn leave_node(&mut self, node: NodeKindData) {
        if self.has_checks {
            self.check(node);
            let current = self.path.pop();
            debug_assert_eq!(current, Some(node.node_id()));
        }
    }

    #[inline]
    fn visit_program(&mut self, node: Program) {
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        if !self.has_checks {
            let body = node.body(self.ast);
            if self.is_ts {
                self.visit_stmt_list_fast::<true>(body);
            } else {
                self.visit_stmt_list_fast::<false>(body);
            }
        } else {
            node.visit_children_with(self);
        }
        self.leave_node(NodeKindData::Program(node));
        self.leave_ts_container(node.node_id());
    }

    #[inline]
    fn visit_object_expression(&mut self, node: ObjectExpression) {
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.leave_node(NodeKindData::ObjectExpression(node));
        self.leave_ts_container(node.node_id());
    }

    #[inline]
    fn visit_update_expression(&mut self, node: UpdateExpression) {
        self.enter_node(node.node_id());
        let argument = node.argument(self.ast);
        let flags = self.assignment_reference_flags(true);
        self.visit_with_reference_flags(argument, flags);
        self.leave_node(NodeKindData::UpdateExpression(node));
    }

    #[inline]
    fn visit_assignment_expression(&mut self, node: AssignmentExpression) {
        self.enter_node(node.node_id());
        let left = node.left(self.ast);
        let read = node.operator(self.ast) != AssignmentOperator::Assign;
        let flags = self.assignment_reference_flags(read);
        self.visit_with_reference_flags(left, flags);
        node.right(self.ast).visit_with(self);
        self.leave_node(NodeKindData::AssignmentExpression(node));
    }

    #[inline(always)]
    fn visit_stmt(&mut self, node: Stmt) {
        if !self.has_checks {
            if self.is_ts {
                self.visit_stmt_fast::<true>(node);
            } else {
                self.visit_stmt_fast::<false>(node);
            }
            return;
        }
        node.visit_children_with(self);
    }

    #[inline(always)]
    fn visit_expr(&mut self, node: Expr) {
        if !self.has_checks && self.reference_flags == self.default_reference_flags {
            if self.is_ts {
                self.visit_expr_inline::<true>(node.node_id());
            } else {
                self.visit_expr_inline::<false>(node.node_id());
            }
            return;
        }
        node.visit_children_with(self);
    }

    #[inline]
    fn visit_member_expression(&mut self, mut node: MemberExpression) {
        let node_flags = self.enter_node(node.node_id());
        // Assignment writes the property, not its base. Both the base and a
        // computed property are evaluated as reads.
        let object_flags = self.flags_with_space(node_flags.space);
        if !self.has_checks {
            let tree = self.ast;
            loop {
                if node.computed(tree) {
                    self.visit_with_reference_flags(node.object(tree), object_flags);
                    node.property(tree).visit_with(self);
                    return;
                }
                let object = node.object(tree);
                match tree.kind_data(object.node_id()) {
                    NodeKindData::MemberExpression(inner) => {
                        node = inner;
                    }
                    NodeKindData::IdentifierReference(ident) => {
                        self.record_identifier_reference(ident, object_flags);
                        return;
                    }
                    NodeKindData::ThisExpression(_) => return,
                    _ => {
                        self.visit_with_reference_flags(object, object_flags);
                        return;
                    }
                }
            }
        }
        self.visit_with_reference_flags(node.object(self.ast), object_flags);
        if self.has_checks || node.computed(self.ast) {
            node.property(self.ast).visit_with(self);
        }
        self.leave_node(NodeKindData::MemberExpression(node));
    }

    #[inline]
    fn visit_object_property(&mut self, node: swc_next_ecma_ast::ObjectProperty) {
        self.enter_node(node.node_id());
        let tree = self.ast;
        if self.has_checks || node.computed(tree) {
            node.key(tree).visit_with(self);
        }
        node.value(tree).visit_with(self);
        self.leave_node(NodeKindData::ObjectProperty(node));
    }

    #[inline]
    fn visit_method_definition(&mut self, node: MethodDefinition) {
        self.enter_node(node.node_id());
        let tree = self.ast;
        node.decorators(tree).visit_with(self);
        if self.has_checks || node.computed(tree) {
            node.key(tree).visit_with(self);
        }
        node.value(tree).visit_with(self);
        self.leave_node(NodeKindData::MethodDefinition(node));
    }

    #[inline]
    fn visit_parenthesized_expression(&mut self, node: ParenthesizedExpression) {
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

    // These leaves have no binding actions. Consume pending reference flags.
    #[inline(always)]
    fn visit_this_expression(&mut self, _node: ThisExpression) {
        if self.is_ts || self.has_checks {
            self.take_reference_flags();
        }
    }

    #[inline(always)]
    fn visit_boolean_literal(&mut self, _node: BooleanLiteral) {
        if self.is_ts || self.has_checks {
            self.take_reference_flags();
        }
    }

    #[inline(always)]
    fn visit_identifier_name(&mut self, _node: IdentifierName) {
        if self.is_ts || self.has_checks {
            self.take_reference_flags();
        }
    }

    #[inline(always)]
    fn visit_string_literal(&mut self, node: swc_next_ecma_ast::StringLiteral) {
        if self.check_syntax.octal_escapes() {
            js::check_string_literal(self, node);
        }
    }

    #[inline(always)]
    fn visit_numeric_literal(&mut self, node: swc_next_ecma_ast::NumericLiteral) {
        if self.check_syntax.legacy_numeric_literals() {
            js::check_numeric_literal(self, node);
        }
    }

    #[inline(always)]
    fn visit_null_literal(&mut self, _node: swc_next_ecma_ast::NullLiteral) {}

    #[inline(always)]
    fn visit_big_int_literal(&mut self, _node: swc_next_ecma_ast::BigIntLiteral) {}

    #[inline(always)]
    fn visit_reg_exp_literal(&mut self, node: swc_next_ecma_ast::RegExpLiteral) {
        if self.check_syntax.regexp_literals() {
            js::check_reg_exp_literal(self, node);
        }
    }

    #[inline(always)]
    fn visit_template_element(&mut self, _node: swc_next_ecma_ast::TemplateElement) {}

    #[inline(always)]
    fn visit_private_identifier(&mut self, _node: swc_next_ecma_ast::PrivateIdentifier) {}

    #[inline(always)]
    fn visit_label_identifier(&mut self, node: swc_next_ecma_ast::LabelIdentifier) {
        if self.check_syntax.strict_reserved_words() {
            js::check_label_identifier(self, node);
        }
    }

    #[inline(always)]
    fn visit_super(&mut self, _node: swc_next_ecma_ast::Super) {}

    #[inline(always)]
    fn visit_empty_statement(&mut self, _node: swc_next_ecma_ast::EmptyStatement) {}

    #[inline(always)]
    fn visit_debugger_statement(&mut self, _node: swc_next_ecma_ast::DebuggerStatement) {}

    #[inline(always)]
    fn visit_hashbang(&mut self, _node: swc_next_ecma_ast::Hashbang) {}

    #[inline(always)]
    fn visit_ts_any_keyword(&mut self, _node: swc_next_ecma_ast::TsAnyKeyword) {}

    #[inline(always)]
    fn visit_ts_unknown_keyword(&mut self, _node: swc_next_ecma_ast::TsUnknownKeyword) {}

    #[inline(always)]
    fn visit_ts_never_keyword(&mut self, _node: swc_next_ecma_ast::TsNeverKeyword) {}

    #[inline(always)]
    fn visit_ts_void_keyword(&mut self, _node: swc_next_ecma_ast::TsVoidKeyword) {}

    #[inline(always)]
    fn visit_ts_null_keyword(&mut self, _node: swc_next_ecma_ast::TsNullKeyword) {}

    #[inline(always)]
    fn visit_ts_undefined_keyword(&mut self, _node: swc_next_ecma_ast::TsUndefinedKeyword) {}

    #[inline(always)]
    fn visit_ts_string_keyword(&mut self, _node: swc_next_ecma_ast::TsStringKeyword) {}

    #[inline(always)]
    fn visit_ts_number_keyword(&mut self, _node: swc_next_ecma_ast::TsNumberKeyword) {}

    #[inline(always)]
    fn visit_ts_big_int_keyword(&mut self, _node: swc_next_ecma_ast::TsBigIntKeyword) {}

    #[inline(always)]
    fn visit_ts_boolean_keyword(&mut self, _node: swc_next_ecma_ast::TsBooleanKeyword) {}

    #[inline(always)]
    fn visit_ts_symbol_keyword(&mut self, _node: swc_next_ecma_ast::TsSymbolKeyword) {}

    #[inline(always)]
    fn visit_ts_object_keyword(&mut self, _node: swc_next_ecma_ast::TsObjectKeyword) {}

    #[inline(always)]
    fn visit_ts_intrinsic_keyword(&mut self, _node: swc_next_ecma_ast::TsIntrinsicKeyword) {}

    #[inline(always)]
    fn visit_ts_this_type(&mut self, _node: swc_next_ecma_ast::TsThisType) {}

    #[inline(always)]
    fn visit_jsx_opening_fragment(&mut self, _node: swc_next_ecma_ast::JsxOpeningFragment) {}

    #[inline(always)]
    fn visit_jsx_closing_fragment(&mut self, _node: swc_next_ecma_ast::JsxClosingFragment) {}

    #[inline(always)]
    fn visit_jsx_identifier(&mut self, _node: swc_next_ecma_ast::JsxIdentifier) {}

    #[inline(always)]
    fn visit_jsx_empty_expression(&mut self, _node: swc_next_ecma_ast::JsxEmptyExpression) {}

    #[inline(always)]
    fn visit_jsx_text(&mut self, _node: swc_next_ecma_ast::JsxText) {}

    #[inline]
    fn visit_identifier_reference(&mut self, node: IdentifierReference) {
        if self.check_syntax.identifier_references() {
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
        let prepared = if self.check_syntax.binding_identifiers() {
            self.check_binding_identifier_cold(node)
        } else {
            self.take_reference_flags();
            None
        };
        if let Some(prepared) = prepared {
            self.symbols.declare_prepared_binding_identifier(
                self.ast,
                node,
                &self.scope,
                self.current_scope,
                prepared,
            );
        } else if !self.is_ts {
            self.symbols.declare_js_binding_identifier(
                self.ast,
                node,
                &self.scope,
                self.current_scope,
            );
        } else {
            self.symbols.declare_binding_identifier(
                self.ast,
                node,
                &self.scope,
                self.current_scope,
            );
        }
    }

    #[inline]
    fn visit_assignment_pattern(&mut self, node: AssignmentPattern) {
        let node_flags = self.enter_node(node.node_id());
        self.visit_with_reference_flags(node.left(self.ast), node_flags);
        node.right(self.ast).visit_with(self);
        self.leave_node(NodeKindData::AssignmentPattern(node));
    }

    #[inline]
    fn visit_binding_rest_element(&mut self, node: BindingRestElement) {
        let node_flags = self.enter_node(node.node_id());
        self.visit_with_reference_flags(node.argument(self.ast), node_flags);
        self.leave_node(NodeKindData::BindingRestElement(node));
    }

    #[inline]
    fn visit_array_pattern(&mut self, node: ArrayPattern) {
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
        let node_flags = self.enter_node(node.node_id());
        let computed = node.computed(self.ast);
        if self.has_checks || computed {
            if node_flags.space.in_type_position() {
                self.visit_type_member_key(node.key(self.ast), computed);
            } else {
                node.key(self.ast).visit_with(self);
            }
        }
        self.visit_with_reference_flags(node.value(self.ast), node_flags);
        self.leave_node(NodeKindData::BindingProperty(node));
    }

    #[inline]
    fn visit_variable_declaration(&mut self, node: VariableDeclaration) {
        // Pure-JS fast path (`!has_checks && !is_ts`): bind plain identifiers directly.
        if !self.has_checks && !self.is_ts {
            self.visit_variable_declaration_js_fast(node);
            return;
        }
        self.enter_node(node.node_id());
        let saved = self.symbols.enter_variable_declaration(
            self.ast,
            node,
            &self.scope,
            self.current_scope,
        );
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
        let saved_scope = if shares_catch_scope {
            self.current_scope
        } else {
            self.push_block_scope(node.node_id())
        };
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        if !self.has_checks {
            let body = node.body(self.ast);
            if self.is_ts {
                self.visit_stmt_list_fast::<true>(body);
            } else {
                self.visit_stmt_list_fast::<false>(body);
            }
        } else {
            node.visit_children_with(self);
        }
        self.current_scope = saved_scope;
        self.leave_node(NodeKindData::BlockStatement(node));
        self.leave_ts_container(node.node_id());
    }

    /// Per section 14.12, the CaseBlock grammar permits at most one DefaultClause.
    fn visit_switch_statement(&mut self, node: SwitchStatement) {
        self.enter_ts_container(node.node_id());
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
        self.leave_ts_container(node.node_id());
        self.current_scope = saved_scope;
    }

    fn visit_for_statement(&mut self, node: ForStatement) {
        let saved_scope = self.current_scope;
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.current_scope = saved_scope;
        self.leave_node(NodeKindData::ForStatement(node));
        self.leave_ts_container(node.node_id());
    }

    /// <https://tc39.es/ecma262/#sec-for-in-and-for-of-statements-static-semantics-early-errors>
    fn visit_for_in_statement(&mut self, node: ForInStatement) {
        let saved_scope = self.current_scope;
        let scope_flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), scope_flags);
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        let flags = self.assignment_reference_flags(false);
        self.visit_with_reference_flags(node.left(self.ast), flags);
        node.right(self.ast).visit_with(self);
        node.body(self.ast).visit_with(self);
        self.leave_node(NodeKindData::ForInStatement(node));
        self.leave_ts_container(node.node_id());
        self.current_scope = saved_scope;
    }

    /// <https://tc39.es/ecma262/#sec-for-in-and-for-of-statements-static-semantics-early-errors>
    fn visit_for_of_statement(&mut self, node: ForOfStatement) {
        let saved_scope = self.current_scope;
        let scope_flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), scope_flags);
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        let flags = self.assignment_reference_flags(false);
        self.visit_with_reference_flags(node.left(self.ast), flags);
        node.right(self.ast).visit_with(self);
        node.body(self.ast).visit_with(self);
        self.leave_node(NodeKindData::ForOfStatement(node));
        self.leave_ts_container(node.node_id());
        self.current_scope = saved_scope;
    }

    fn visit_catch_clause(&mut self, node: CatchClause) {
        let tree = self.ast;
        // Pure-JS fast path (`!has_checks && !is_ts`): bind simple catch params directly.
        if !self.has_checks && !self.is_ts {
            self.visit_catch_clause_js_fast(node);
            return;
        }
        let saved_scope = self.current_scope;
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        let current = self.current_scope;
        let saved_ctx = self.symbols.enter_catch_clause(current);
        let param = node.param(tree);
        param.visit_with(self);
        if self.is_ts {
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
        self.symbols.restore_context(saved_ctx);
        self.current_scope = saved_scope;
        self.leave_node(NodeKindData::CatchClause(node));
        self.leave_ts_container(node.node_id());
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
            self.current_scope_mut().flags.insert(ScopeFlags::STRICT);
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
        if !self.has_checks && !self.is_ts {
            self.visit_function_js_fast(node);
            return;
        }
        self.visit_function_slow(node);
    }

    fn visit_ts_function(&mut self, node: TsFunction) {
        let saved_scope = self.current_scope;
        let flags = self.inherit_strict_flag();
        self.push_function_scope(node.node_id(), flags);
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        let saved_ctx = {
            let builder = &mut *self;
            builder
                .symbols
                .enter_ts_function(&builder.scope, builder.current_scope)
        };
        node.id(self.ast).visit_with(self);
        node.type_parameters(self.ast).visit_with(self);
        node.this_param(self.ast).visit_with(self);
        let flags = self.flags_with_space(ReferenceSpace::Typeof);
        self.visit_with_reference_context(node.params(self.ast), flags);
        if let Some(return_type) = node.return_type(self.ast) {
            let prev = self.ts_return_annotation.replace(return_type.node_id());
            return_type.visit_with(self);
            self.ts_return_annotation = prev;
        }
        self.symbols.restore_context(saved_ctx);
        self.current_scope = saved_scope;
        self.leave_node(NodeKindData::TsFunction(node));
        self.leave_ts_container(node.node_id());
    }

    fn visit_arrow_function_expression(&mut self, node: ArrowFunctionExpression) {
        if !self.has_checks && !self.is_ts {
            self.visit_arrow_function_expression_js_fast(node);
            return;
        }
        let tree = self.ast;
        let saved_scope = self.current_scope;
        let body_node = node.body(tree);
        let body_data = tree.kind_data(body_node.node_id());
        let function_body = match body_data {
            NodeKindData::FunctionBody(body) => Some(body),
            _ => None,
        };
        let parent_strict = self
            .scope
            .get(saved_scope)
            .flags
            .contains(ScopeFlags::STRICT);
        let flags = if parent_strict
            || function_body.is_some_and(|body| self.has_retroactive_use_strict(body))
        {
            ScopeFlags::STRICT
        } else {
            ScopeFlags::empty()
        };
        self.push_scope(ScopeKind::Function, node.node_id(), flags);
        let export_state = self.symbols.enter_arrow_function_expression();
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        if self.is_ts {
            node.type_parameters(tree).visit_with(self);
        }
        let params = node.params(tree);
        params.visit_with(self);
        let has_param_expr = function_body.is_some()
            && (!params.items(tree).is_empty() || params.rest(tree).is_some())
            && ecmascript::find_parameter_expression(tree, params).is_some();
        if self.is_ts
            && let Some(return_type) = node.return_type(tree)
        {
            let prev = self.ts_return_annotation.replace(return_type.node_id());
            return_type.visit_with(self);
            self.ts_return_annotation = prev;
        }
        if let Some(body) = function_body {
            self.visit_function_body_with_params(body, has_param_expr);
        } else if !self.has_checks {
            self.visit_expr_inline_data::<true>(body_data);
        } else {
            body_node.visit_with(self);
        }
        self.symbols.exit_arrow_function_expression(export_state);
        self.current_scope = saved_scope;
        self.leave_node(NodeKindData::ArrowFunctionExpression(node));
        self.leave_ts_container(node.node_id());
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
        let parameter_view = self.is_ts && self.ast.is_ts();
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
        self.push_scope(ScopeKind::Class, node.node_id(), ScopeFlags::STRICT);
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        let saved_ctx = {
            let builder = &mut *self;
            builder
                .symbols
                .enter_class(builder.ast, node, &builder.scope, builder.current_scope)
        };
        let decorators = node.decorators(tree);
        if !decorators.is_empty() {
            let prev = self.decorator_class_type.replace(node.class_type(tree));
            decorators.visit_with(self);
            self.decorator_class_type = prev;
        }
        node.id(tree).visit_with(self);
        if self.is_ts {
            node.type_parameters(tree).visit_with(self);
        }
        node.super_class(tree).visit_with(self);
        if self.is_ts {
            node.super_type_arguments(tree).visit_with(self);
            node.implements(tree).visit_with(self);
        }
        node.body(tree).visit_with(self);
        self.symbols.restore_context(saved_ctx);
        self.exit_scope(node.node_id());
        self.leave_node(NodeKindData::Class(node));
        self.leave_ts_container(node.node_id());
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
        let flags = self.inherit_strict_flag() | ScopeFlags::ARGUMENTS_BARRIER;
        self.push_scope(ScopeKind::StaticBlock, node.node_id(), flags);
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.exit_scope(node.node_id());
        self.leave_node(NodeKindData::StaticBlock(node));
        self.leave_ts_container(node.node_id());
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
                    let flags = self.scope.get(outer).flags & ScopeFlags::STRICT;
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
        let saved_ctx = {
            let builder = &mut *self;
            builder
                .symbols
                .enter_import_declaration(builder.ast, node, builder.current_scope)
        };
        node.visit_children_with(self);
        self.symbols.restore_context(saved_ctx);
        self.leave_node(NodeKindData::ImportDeclaration(node));
    }

    fn visit_import_specifier(&mut self, node: ImportSpecifier) {
        self.enter_node(node.node_id());
        let saved_ctx = {
            let builder = &mut *self;
            builder.symbols.enter_import_specifier(builder.ast, node)
        };
        node.visit_children_with(self);
        self.symbols.restore_context(saved_ctx);
        self.leave_node(NodeKindData::ImportSpecifier(node));
    }

    fn visit_ts_import_equals_declaration(&mut self, node: TsImportEqualsDeclaration) {
        self.enter_node(node.node_id());
        let import_kind = node.import_kind(self.ast);
        let current = self.current_scope;
        let saved_ctx = self
            .symbols
            .enter_ts_import_equals_declaration(import_kind, current);
        let mut flags = self.flags_with_space(ReferenceSpace::Any);
        if import_kind == ImportOrExportKind::Type {
            flags = flags.no_access();
        }
        self.visit_with_reference_flags(node.id(self.ast), flags);
        let target_flags = flags.with_space(ReferenceSpace::Namespace);
        self.visit_with_reference_flags(node.module_reference(self.ast), target_flags);
        let tree = self.ast;
        let current_scope = self.current_scope;
        self.symbols
            .record_ts_import_equals_target(tree, node, current_scope);
        self.symbols.restore_context(saved_ctx);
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
            let builder = &mut *self;
            builder.symbols.add_local_export_reference(
                builder.ast,
                node,
                &builder.scope,
                builder.current_scope,
                flags,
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
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        let saved_ctx = {
            let builder = &mut *self;
            builder
                .symbols
                .enter_ts_enum_declaration(builder.ast, node, builder.current_scope)
        };
        let id = node.id(self.ast);
        id.visit_with(self);
        let owner = self
            .symbols
            .symbol_of_node(id.node_id())
            .expect("an enum declaration has a symbol");
        self.symbols.enter_ts_enum_members(owner);
        node.body(self.ast).visit_with(self);
        self.symbols.exit_ts_enum_members(owner);
        self.symbols.restore_context(saved_ctx);
        self.leave_node(NodeKindData::TsEnumDeclaration(node));
        self.leave_ts_container(node.node_id());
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
            let builder = &mut *self;
            builder.symbols.prepare_ts_enum_member(
                builder.ast,
                node,
                &builder.scope,
                builder.current_scope,
            )
        };
        if let Some(prepared) = prepared {
            if self.check_syntax.redeclarations() {
                declarations::check_prepared_redeclaration(self, prepared);
            }
            let tree = self.ast;
            self.symbols.declare_prepared_ts_enum_member(tree, prepared);
        }
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsEnumMember(node));
    }

    fn visit_ts_module_declaration(&mut self, node: TsModuleDeclaration) {
        self.enter_node(node.node_id());
        let saved_ctx = {
            let builder = &mut *self;
            builder
                .symbols
                .enter_ts_module_declaration(builder.ast, node, builder.current_scope)
        };
        let name = node.id(self.ast);
        let was_in_ts_module_name = std::mem::replace(&mut self.in_ts_module_name, true);
        name.visit_with(self);
        self.in_ts_module_name = was_in_ts_module_name;
        node.attributes(self.ast).visit_with(self);
        let tree = self.ast;
        let declarations = self.symbols.enter_ts_module_body(tree, node);
        if self.check_syntax.redeclarations() {
            for prepared in declarations {
                declarations::check_prepared_redeclaration(self, prepared);
            }
        }
        node.body(self.ast).visit_with(self);
        self.symbols.exit_ts_module_body();
        self.symbols.restore_context(saved_ctx);
        self.leave_node(NodeKindData::TsModuleDeclaration(node));
    }

    fn visit_ts_module_block(&mut self, node: TsModuleBlock) {
        self.ts_namespace_depth += 1;
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::TsModule, node.node_id(), flags);
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        let current = self.current_scope;
        self.symbols.enter_ts_module_block(current);
        node.visit_children_with(self);
        debug_assert!(self.ts_namespace_depth > 0);
        self.exit_scope(node.node_id());
        self.ts_namespace_depth -= 1;
        self.leave_node(NodeKindData::TsModuleBlock(node));
        self.leave_ts_container(node.node_id());
    }

    fn visit_ts_global_declaration(&mut self, node: TsGlobalDeclaration) {
        self.enter_node(node.node_id());
        let tree = self.ast;
        let saved_ctx = self.symbols.enter_ts_global_declaration(tree, node);
        node.visit_children_with(self);
        self.symbols.exit_ts_global_declaration(saved_ctx);
        self.leave_node(NodeKindData::TsGlobalDeclaration(node));
    }

    fn visit_ts_namespace_export_declaration(&mut self, node: TsNamespaceExportDeclaration) {
        self.enter_node(node.node_id());
        if self.symbols.in_unsupported_ts_external_module() {
            self.leave_node(NodeKindData::TsNamespaceExportDeclaration(node));
            return;
        }
        {
            let builder = &mut *self;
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
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        let saved_ctx = {
            let builder = &mut *self;
            builder.symbols.enter_ts_type_alias_declaration(
                builder.ast,
                node,
                &builder.scope,
                builder.current_scope,
            )
        };
        node.visit_children_with(self);
        self.symbols.restore_context(saved_ctx);
        self.exit_scope(node.node_id());
        self.leave_node(NodeKindData::TsTypeAliasDeclaration(node));
        self.leave_ts_container(node.node_id());
    }

    fn visit_ts_interface_declaration(&mut self, node: TsInterfaceDeclaration) {
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        let saved_ctx = {
            let builder = &mut *self;
            builder.symbols.enter_ts_interface_declaration(
                builder.ast,
                node,
                &builder.scope,
                builder.current_scope,
            )
        };
        node.visit_children_with(self);
        self.symbols.restore_context(saved_ctx);
        self.exit_scope(node.node_id());
        self.leave_node(NodeKindData::TsInterfaceDeclaration(node));
        self.leave_ts_container(node.node_id());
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
        let signature_return = self.ts_return_annotation == Some(node.node_id());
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
        let in_infer_type = self.ts_infer_type_param == Some(node.node_id());
        let saved_ctx = {
            let builder = &mut *self;
            builder.symbols.enter_ts_type_parameter(
                builder.ast,
                in_infer_type,
                &builder.scope,
                builder.current_scope,
            )
        };
        node.name(self.ast).visit_with(self);
        if in_infer_type {
            self.enter_ts_lookup_view(node.node_id(), ScopeKind::TsInferConstraint);
            let builder = &mut *self;
            builder.symbols.expose_ts_infer_parameter(
                builder.ast,
                node.name(builder.ast),
                &builder.scope,
                builder.current_scope,
            );
        }
        node.constraint(self.ast).visit_with(self);
        node.default(self.ast).visit_with(self);
        if in_infer_type {
            self.exit_ts_lookup_view(node.node_id());
        }
        self.symbols.restore_context(saved_ctx);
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
        if self.has_checks {
            ts::check_tuple_optional_type(self, node);
        }
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsOptionalType(node));
        self.exit_type_position(type_position);
    }

    #[inline]
    fn visit_ts_rest_type(&mut self, node: TsRestType) {
        let type_position = self.enter_type_position();
        self.enter_node(node.node_id());
        if self.has_checks {
            ts::check_tuple_rest_type(self, node);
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

    #[inline(always)]
    fn visit_ts_js_doc_unknown_type(&mut self, _node: swc_next_ecma_ast::TsJsDocUnknownType) {}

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
        let param_id = node.type_parameter(self.ast).node_id();
        let prev = self.ts_infer_type_param.replace(param_id);
        node.visit_children_with(self);
        self.ts_infer_type_param = prev;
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
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        node.visit_children_with(self);
        self.leave_node(NodeKindData::TsTypeLiteral(node));
        self.leave_ts_container(node.node_id());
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
            let builder = &mut *self;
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
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        let current = self.current_scope;
        let saved_ctx = self.symbols.enter_ts_function_type(current);
        let return_id = node.return_type(self.ast).node_id();
        let prev = self.ts_return_annotation.replace(return_id);
        node.visit_children_with(self);
        self.ts_return_annotation = prev;
        self.symbols.restore_context(saved_ctx);
        self.exit_scope(node.node_id());
        self.leave_node(NodeKindData::TsFunctionType(node));
        self.leave_ts_container(node.node_id());
        self.exit_type_position(type_position);
    }

    fn visit_ts_constructor_type(&mut self, node: TsConstructorType) {
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        let type_position = self.enter_type_position();
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        let current = self.current_scope;
        let saved_ctx = self.symbols.enter_ts_constructor_type(current);
        let return_id = node.return_type(self.ast).node_id();
        let prev = self.ts_return_annotation.replace(return_id);
        node.visit_children_with(self);
        self.ts_return_annotation = prev;
        self.symbols.restore_context(saved_ctx);
        self.exit_scope(node.node_id());
        self.leave_node(NodeKindData::TsConstructorType(node));
        self.leave_ts_container(node.node_id());
        self.exit_type_position(type_position);
    }

    fn visit_ts_mapped_type(&mut self, node: TsMappedType) {
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        let type_position = self.enter_type_position();
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        let in_infer_type = self.ts_infer_type_param == Some(node.node_id());
        let saved_ctx = {
            let builder = &mut *self;
            builder.symbols.enter_ts_mapped_type(
                in_infer_type,
                &builder.scope,
                builder.current_scope,
            )
        };
        node.visit_children_with(self);
        self.symbols.restore_context(saved_ctx);
        self.exit_scope(node.node_id());
        self.leave_node(NodeKindData::TsMappedType(node));
        self.leave_ts_container(node.node_id());
        self.exit_type_position(type_position);
    }

    fn visit_ts_method_signature(&mut self, node: TsMethodSignature) {
        let type_position = self.enter_type_position();
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        self.visit_type_member_key(node.key(self.ast), node.computed(self.ast));
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        let current = self.current_scope;
        let saved_ctx = self.symbols.enter_ts_method_signature(current);
        node.type_parameters(self.ast).visit_with(self);
        node.this_param(self.ast).visit_with(self);
        node.params(self.ast).visit_with(self);
        if let Some(return_type) = node.return_type(self.ast) {
            let prev = self.ts_return_annotation.replace(return_type.node_id());
            return_type.visit_with(self);
            self.ts_return_annotation = prev;
        }
        self.symbols.restore_context(saved_ctx);
        self.exit_scope(node.node_id());
        self.leave_node(NodeKindData::TsMethodSignature(node));
        self.leave_ts_container(node.node_id());
        self.exit_type_position(type_position);
    }

    fn visit_ts_call_signature_declaration(&mut self, node: TsCallSignatureDeclaration) {
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        let type_position = self.enter_type_position();
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        let current = self.current_scope;
        let saved_ctx = self.symbols.enter_ts_call_signature_declaration(current);
        let return_id = node.return_type(self.ast).map(|ret| ret.node_id());
        let prev = std::mem::replace(&mut self.ts_return_annotation, return_id);
        node.visit_children_with(self);
        self.ts_return_annotation = prev;
        self.symbols.restore_context(saved_ctx);
        self.exit_scope(node.node_id());
        self.leave_node(NodeKindData::TsCallSignatureDeclaration(node));
        self.leave_ts_container(node.node_id());
        self.exit_type_position(type_position);
    }

    fn visit_ts_construct_signature_declaration(&mut self, node: TsConstructSignatureDeclaration) {
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        let type_position = self.enter_type_position();
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        let current = self.current_scope;
        let saved_ctx = self
            .symbols
            .enter_ts_construct_signature_declaration(current);
        let return_id = node.return_type(self.ast).map(|ret| ret.node_id());
        let prev = std::mem::replace(&mut self.ts_return_annotation, return_id);
        node.visit_children_with(self);
        self.ts_return_annotation = prev;
        self.symbols.restore_context(saved_ctx);
        self.exit_scope(node.node_id());
        self.leave_node(NodeKindData::TsConstructSignatureDeclaration(node));
        self.leave_ts_container(node.node_id());
        self.exit_type_position(type_position);
    }

    fn visit_ts_index_signature(&mut self, node: TsIndexSignature) {
        let flags = self.inherit_strict_flag();
        self.push_scope(ScopeKind::Block, node.node_id(), flags);
        let type_position = self.enter_type_position();
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        let current = self.current_scope;
        let saved_ctx = self.symbols.enter_ts_index_signature(current);
        let return_id = node.type_annotation(self.ast).node_id();
        let prev = self.ts_return_annotation.replace(return_id);
        node.visit_children_with(self);
        self.ts_return_annotation = prev;
        self.symbols.restore_context(saved_ctx);
        self.exit_scope(node.node_id());
        self.leave_node(NodeKindData::TsIndexSignature(node));
        self.leave_ts_container(node.node_id());
        self.exit_type_position(type_position);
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
        self.enter_ts_container(node.node_id());
        self.enter_node(node.node_id());
        {
            let builder = &mut *self;
            builder.symbols.add_jsx_opening_element_reference(
                builder.ast,
                node,
                builder.current_scope,
            );
        }
        node.visit_children_with(self);
        self.leave_node(NodeKindData::JsxOpeningElement(node));
        self.leave_ts_container(node.node_id());
    }

    fn visit_jsx_closing_element(&mut self, node: JsxClosingElement) {
        self.enter_node(node.node_id());
        {
            let builder = &mut *self;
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
