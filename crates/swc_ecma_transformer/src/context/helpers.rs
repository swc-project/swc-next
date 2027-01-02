//! Register one helper namespace on first use so each reference resolves
//! immediately. At program exit, modules get a namespace import from
//! `@swc-next/helpers` and scripts get a `require` call. Module conversion
//! can then handle the import alongside the source dependencies.

use super::{BoundIdentifier, TransformCtx, statement_injector::Anchor};
use swc_next_ecma_ast::{
    Argument, BindingIdentifier, BindingPattern, DUMMY_SP, Decl, Expr, ImportDeclarationSpecifier,
    ImportOrExportKind, Program, PropertyKey, ScopeId, Stmt, SubRange, VariableKind,
};
use swc_next_ecma_semantic::SymbolFlags;

pub(crate) use swc_next_helpers::Helper as HelperKind;

#[derive(Default)]
pub(crate) struct Helpers {
    namespace: Option<PreparedHelper>,
}

struct PreparedHelper {
    bound_identifier: BoundIdentifier,
    statement: Stmt,
}

impl Helpers {
    fn bound_identifier(&self) -> Option<BoundIdentifier> {
        self.namespace.as_ref().map(|entry| entry.bound_identifier)
    }

    fn insert(&mut self, prepared: PreparedHelper) {
        let entry = &mut self.namespace;
        debug_assert!(entry.is_none());
        *entry = Some(prepared);
    }

    fn take_statement(&mut self) -> Option<Stmt> {
        self.namespace.take().map(|helper| helper.statement)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.namespace.is_none()
    }
}

impl TransformCtx<'_, '_> {
    /// Create a fresh property access in the evaluation scope, sharing the
    /// program binding with all other helper uses.
    pub(crate) fn helper_reference(&mut self, helper: HelperKind, scope: ScopeId) -> Expr {
        let namespace = match self.state.helpers.bound_identifier() {
            Some(namespace) => namespace,
            None => {
                let prepared = self.prepare_external_helpers();
                let namespace = prepared.bound_identifier;
                self.state.helpers.insert(prepared);
                namespace
            }
        };
        let object = Expr::IdentifierReference(namespace.reference_read(self, scope, DUMMY_SP));
        let name = self.ast.add_utf8(helper.name());
        let property =
            PropertyKey::IdentifierName(self.add_node(|ast| ast.identifier_name(DUMMY_SP, name)));
        Expr::MemberExpression(
            self.add_node(|ast| ast.member_expression(DUMMY_SP, object, property, false, false)),
        )
    }

    fn prepare_external_helpers(&mut self) -> PreparedHelper {
        // A source binding named `_swc_helpers` can shadow the namespace
        // even inside a nested function. Reserve a file-wide name for it.
        let bound_identifier = BoundIdentifier::named(
            self,
            self.program_scope(),
            "_swc_helpers",
            if self.ast.is_module() {
                SymbolFlags::IMPORT
            } else {
                SymbolFlags::FUNCTION_SCOPED_VAR
            },
        );
        if !self.ast.is_module() {
            let scope = self.program_scope();
            let name = self.ast.add_utf8("require");
            let require = self.add_node(|ast| ast.identifier_reference(DUMMY_SP, name));
            let target = self.semantic().binding(scope, b"require");
            self.register_reference(scope, require, target, Default::default());
            let source = self.ast.add_wtf8(swc_next_helpers::MODULE.into());
            let source = Expr::StringLiteral(
                self.add_node(|ast| ast.string_literal(DUMMY_SP, source, ast.empty_utf8())),
            );
            let initializer =
                self.call(Expr::IdentifierReference(require), [Argument::Expr(source)]);
            let statement = self.var_statement(bound_identifier.identifier, initializer);
            return PreparedHelper {
                bound_identifier,
                statement,
            };
        }
        let specifier =
            ImportDeclarationSpecifier::ImportNamespaceSpecifier(self.add_node(|ast| {
                ast.import_namespace_specifier(DUMMY_SP, bound_identifier.identifier)
            }));
        let specifiers = self.ast.add_sub_range([specifier]);
        let source = self.ast.add_wtf8(swc_next_helpers::MODULE.into());
        let source = self.add_node(|ast| ast.string_literal(DUMMY_SP, source, ast.empty_utf8()));
        let statement = Stmt::ImportDeclaration(self.add_node(|ast| {
            ast.import_declaration(
                DUMMY_SP,
                specifiers,
                source,
                SubRange::empty(),
                None,
                ImportOrExportKind::Value,
            )
        }));
        PreparedHelper {
            bound_identifier,
            statement,
        }
    }

    /// Drain the prepared import or `require` into the statement queue.
    /// Flushing that queue keeps the program's directives ahead of the helper.
    pub(crate) fn inject_helpers(&mut self, program: Program) {
        if let Some(statement) = self.state.helpers.take_statement() {
            self.inject_statement(program.node_id(), statement, Anchor::First);
        }
    }

    pub(crate) fn call_set_function_name(
        &mut self,
        target: Expr,
        name: Expr,
        scope: ScopeId,
    ) -> Expr {
        let callee = self.helper_reference(HelperKind::SetFunctionName, scope);
        self.call(callee, [Argument::Expr(target), Argument::Expr(name)])
    }

    pub(crate) fn call_to_property_key(&mut self, argument: Expr, scope: ScopeId) -> Expr {
        let callee = self.helper_reference(HelperKind::ToPropertyKey, scope);
        self.call(callee, [Argument::Expr(argument)])
    }

    /// The callee and arguments must already have their references registered.
    pub(crate) fn call(
        &mut self,
        callee: Expr,
        arguments: impl IntoIterator<Item = Argument>,
    ) -> Expr {
        let arguments = self.ast.add_sub_range(arguments);
        Expr::CallExpression(
            self.add_node(|ast| ast.call_expression(DUMMY_SP, callee, None, arguments, false)),
        )
    }

    pub(crate) fn var_statement(&mut self, binding: BindingIdentifier, init: Expr) -> Stmt {
        self.binding_statement(VariableKind::Var, binding, Some(init))
    }

    pub(crate) fn binding_statement(
        &mut self,
        kind: VariableKind,
        binding: BindingIdentifier,
        init: Option<Expr>,
    ) -> Stmt {
        let declarator = self.add_node(|ast| {
            ast.variable_declarator(
                DUMMY_SP,
                BindingPattern::BindingIdentifier(binding),
                None,
                init,
                false,
            )
        });
        let declarators = self.ast.add_sub_range([declarator]);
        Stmt::Declaration(Decl::VariableDeclaration(self.add_node(|ast| {
            ast.variable_declaration(DUMMY_SP, kind, declarators, false)
        })))
    }
}
