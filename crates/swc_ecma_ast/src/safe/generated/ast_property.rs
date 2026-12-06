#![allow(unused, clippy::useless_conversion)]
use crate::safe::{Ast, Key};
use crate::*;
impl<'id> Key<'id, Program> {
    #[inline(always)]
    pub fn directives(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<Directive>> {
        Key::new(self.raw.directives(&ast.inner))
    }
    #[inline(always)]
    pub fn body(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<Stmt>> {
        Key::new(self.raw.body(&ast.inner))
    }
    #[inline(always)]
    pub fn hashbang(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Hashbang>> {
        (self.raw.hashbang(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn set_directives(self, ast: &mut Ast<'_, 'id>, directives: Key<'id, SubRange<Directive>>) {
        self.raw.set_directives(&mut ast.inner, (directives).raw);
    }
    #[inline(always)]
    pub fn set_body(self, ast: &mut Ast<'_, 'id>, body: Key<'id, SubRange<Stmt>>) {
        self.raw.set_body(&mut ast.inner, (body).raw);
    }
    #[inline(always)]
    pub fn set_hashbang(self, ast: &mut Ast<'_, 'id>, hashbang: Option<Key<'id, Hashbang>>) {
        self.raw
            .set_hashbang(&mut ast.inner, (hashbang).map(Key::into_raw));
    }
}
impl<'id> Key<'id, Stmt> {
    #[inline(always)]
    pub fn is_block_statement(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_block_statement(&ast.inner)
    }
    #[inline(always)]
    pub fn is_break_statement(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_break_statement(&ast.inner)
    }
    #[inline(always)]
    pub fn is_continue_statement(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_continue_statement(&ast.inner)
    }
    #[inline(always)]
    pub fn is_debugger_statement(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_debugger_statement(&ast.inner)
    }
    #[inline(always)]
    pub fn is_do_while_statement(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_do_while_statement(&ast.inner)
    }
    #[inline(always)]
    pub fn is_empty_statement(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_empty_statement(&ast.inner)
    }
    #[inline(always)]
    pub fn is_expression_statement(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_expression_statement(&ast.inner)
    }
    #[inline(always)]
    pub fn is_for_in_statement(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_for_in_statement(&ast.inner)
    }
    #[inline(always)]
    pub fn is_for_of_statement(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_for_of_statement(&ast.inner)
    }
    #[inline(always)]
    pub fn is_for_statement(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_for_statement(&ast.inner)
    }
    #[inline(always)]
    pub fn is_if_statement(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_if_statement(&ast.inner)
    }
    #[inline(always)]
    pub fn is_labeled_statement(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_labeled_statement(&ast.inner)
    }
    #[inline(always)]
    pub fn is_return_statement(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_return_statement(&ast.inner)
    }
    #[inline(always)]
    pub fn is_switch_statement(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_switch_statement(&ast.inner)
    }
    #[inline(always)]
    pub fn is_throw_statement(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_throw_statement(&ast.inner)
    }
    #[inline(always)]
    pub fn is_try_statement(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_try_statement(&ast.inner)
    }
    #[inline(always)]
    pub fn is_while_statement(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_while_statement(&ast.inner)
    }
    #[inline(always)]
    pub fn is_with_statement(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_with_statement(&ast.inner)
    }
    #[inline(always)]
    pub fn is_declaration(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_declaration(&ast.inner)
    }
    #[inline(always)]
    pub fn is_import_declaration(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_import_declaration(&ast.inner)
    }
    #[inline(always)]
    pub fn is_export_named_declaration(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_export_named_declaration(&ast.inner)
    }
    #[inline(always)]
    pub fn is_export_default_declaration(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_export_default_declaration(&ast.inner)
    }
    #[inline(always)]
    pub fn is_export_all_declaration(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_export_all_declaration(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_export_assignment(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_export_assignment(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_namespace_export_declaration(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_namespace_export_declaration(&ast.inner)
    }
    #[inline(always)]
    pub fn as_block_statement(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, BlockStatement>> {
        self.raw.as_block_statement(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_break_statement(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, BreakStatement>> {
        self.raw.as_break_statement(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_continue_statement(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, ContinueStatement>> {
        self.raw.as_continue_statement(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_debugger_statement(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, DebuggerStatement>> {
        self.raw.as_debugger_statement(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_do_while_statement(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, DoWhileStatement>> {
        self.raw.as_do_while_statement(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_empty_statement(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, EmptyStatement>> {
        self.raw.as_empty_statement(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_expression_statement(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, ExpressionStatement>> {
        self.raw.as_expression_statement(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_for_in_statement(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, ForInStatement>> {
        self.raw.as_for_in_statement(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_for_of_statement(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, ForOfStatement>> {
        self.raw.as_for_of_statement(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_for_statement(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, ForStatement>> {
        self.raw.as_for_statement(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_if_statement(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, IfStatement>> {
        self.raw.as_if_statement(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_labeled_statement(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, LabeledStatement>> {
        self.raw.as_labeled_statement(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_return_statement(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, ReturnStatement>> {
        self.raw.as_return_statement(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_switch_statement(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, SwitchStatement>> {
        self.raw.as_switch_statement(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_throw_statement(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, ThrowStatement>> {
        self.raw.as_throw_statement(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_try_statement(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TryStatement>> {
        self.raw.as_try_statement(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_while_statement(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, WhileStatement>> {
        self.raw.as_while_statement(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_with_statement(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, WithStatement>> {
        self.raw.as_with_statement(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_declaration(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Decl>> {
        self.raw.as_declaration(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_import_declaration(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, ImportDeclaration>> {
        self.raw.as_import_declaration(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_export_named_declaration(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, ExportNamedDeclaration>> {
        self.raw
            .as_export_named_declaration(&ast.inner)
            .map(Key::new)
    }
    #[inline(always)]
    pub fn as_export_default_declaration(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, ExportDefaultDeclaration>> {
        self.raw
            .as_export_default_declaration(&ast.inner)
            .map(Key::new)
    }
    #[inline(always)]
    pub fn as_export_all_declaration(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, ExportAllDeclaration>> {
        self.raw.as_export_all_declaration(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_export_assignment(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsExportAssignment>> {
        self.raw.as_ts_export_assignment(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_namespace_export_declaration(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsNamespaceExportDeclaration>> {
        self.raw
            .as_ts_namespace_export_declaration(&ast.inner)
            .map(Key::new)
    }
}
impl<'id> Key<'id, Decl> {
    #[inline(always)]
    pub fn is_variable_declaration(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_variable_declaration(&ast.inner)
    }
    #[inline(always)]
    pub fn is_function(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_function(&ast.inner)
    }
    #[inline(always)]
    pub fn is_class(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_class(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_function(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_function(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_type_alias_declaration(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_type_alias_declaration(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_interface_declaration(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_interface_declaration(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_enum_declaration(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_enum_declaration(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_module_declaration(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_module_declaration(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_global_declaration(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_global_declaration(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_import_equals_declaration(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_import_equals_declaration(&ast.inner)
    }
    #[inline(always)]
    pub fn as_variable_declaration(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, VariableDeclaration>> {
        self.raw.as_variable_declaration(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_function(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Function>> {
        self.raw.as_function(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_class(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Class>> {
        self.raw.as_class(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_function(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsFunction>> {
        self.raw.as_ts_function(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_type_alias_declaration(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsTypeAliasDeclaration>> {
        self.raw
            .as_ts_type_alias_declaration(&ast.inner)
            .map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_interface_declaration(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsInterfaceDeclaration>> {
        self.raw
            .as_ts_interface_declaration(&ast.inner)
            .map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_enum_declaration(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsEnumDeclaration>> {
        self.raw.as_ts_enum_declaration(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_module_declaration(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsModuleDeclaration>> {
        self.raw.as_ts_module_declaration(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_global_declaration(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsGlobalDeclaration>> {
        self.raw.as_ts_global_declaration(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_import_equals_declaration(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsImportEqualsDeclaration>> {
        self.raw
            .as_ts_import_equals_declaration(&ast.inner)
            .map(Key::new)
    }
}
impl<'id> Key<'id, Expr> {
    #[inline(always)]
    pub fn is_identifier_reference(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_identifier_reference(&ast.inner)
    }
    #[inline(always)]
    pub fn is_this_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_this_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_super(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_super(&ast.inner)
    }
    #[inline(always)]
    pub fn is_meta_property(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_meta_property(&ast.inner)
    }
    #[inline(always)]
    pub fn is_string_literal(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_string_literal(&ast.inner)
    }
    #[inline(always)]
    pub fn is_numeric_literal(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_numeric_literal(&ast.inner)
    }
    #[inline(always)]
    pub fn is_big_int_literal(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_big_int_literal(&ast.inner)
    }
    #[inline(always)]
    pub fn is_boolean_literal(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_boolean_literal(&ast.inner)
    }
    #[inline(always)]
    pub fn is_null_literal(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_null_literal(&ast.inner)
    }
    #[inline(always)]
    pub fn is_reg_exp_literal(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_reg_exp_literal(&ast.inner)
    }
    #[inline(always)]
    pub fn is_template_literal(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_template_literal(&ast.inner)
    }
    #[inline(always)]
    pub fn is_binary_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_binary_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_logical_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_logical_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_unary_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_unary_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_update_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_update_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_assignment_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_assignment_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_conditional_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_conditional_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_sequence_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_sequence_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_member_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_member_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_call_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_call_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_chain_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_chain_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_new_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_new_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_tagged_template_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_tagged_template_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_arrow_function_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_arrow_function_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_array_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_array_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_object_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_object_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_parenthesized_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_parenthesized_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_function(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_function(&ast.inner)
    }
    #[inline(always)]
    pub fn is_class(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_class(&ast.inner)
    }
    #[inline(always)]
    pub fn is_import_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_import_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_await_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_await_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_yield_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_yield_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_private_identifier(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_private_identifier(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_as_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_as_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_satisfies_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_satisfies_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_type_assertion(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_type_assertion(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_non_null_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_non_null_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_instantiation_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_instantiation_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_jsx_element(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_jsx_element(&ast.inner)
    }
    #[inline(always)]
    pub fn is_jsx_fragment(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_jsx_fragment(&ast.inner)
    }
    #[inline(always)]
    pub fn as_identifier_reference(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, IdentifierReference>> {
        self.raw.as_identifier_reference(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_this_expression(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, ThisExpression>> {
        self.raw.as_this_expression(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_super(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Super>> {
        self.raw.as_super(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_meta_property(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, MetaProperty>> {
        self.raw.as_meta_property(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_string_literal(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, StringLiteral>> {
        self.raw.as_string_literal(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_numeric_literal(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, NumericLiteral>> {
        self.raw.as_numeric_literal(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_big_int_literal(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, BigIntLiteral>> {
        self.raw.as_big_int_literal(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_boolean_literal(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, BooleanLiteral>> {
        self.raw.as_boolean_literal(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_null_literal(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, NullLiteral>> {
        self.raw.as_null_literal(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_reg_exp_literal(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, RegExpLiteral>> {
        self.raw.as_reg_exp_literal(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_template_literal(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TemplateLiteral>> {
        self.raw.as_template_literal(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_binary_expression(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, BinaryExpression>> {
        self.raw.as_binary_expression(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_logical_expression(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, LogicalExpression>> {
        self.raw.as_logical_expression(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_unary_expression(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, UnaryExpression>> {
        self.raw.as_unary_expression(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_update_expression(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, UpdateExpression>> {
        self.raw.as_update_expression(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_assignment_expression(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, AssignmentExpression>> {
        self.raw.as_assignment_expression(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_conditional_expression(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, ConditionalExpression>> {
        self.raw.as_conditional_expression(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_sequence_expression(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, SequenceExpression>> {
        self.raw.as_sequence_expression(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_member_expression(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, MemberExpression>> {
        self.raw.as_member_expression(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_call_expression(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, CallExpression>> {
        self.raw.as_call_expression(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_chain_expression(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, ChainExpression>> {
        self.raw.as_chain_expression(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_new_expression(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, NewExpression>> {
        self.raw.as_new_expression(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_tagged_template_expression(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TaggedTemplateExpression>> {
        self.raw
            .as_tagged_template_expression(&ast.inner)
            .map(Key::new)
    }
    #[inline(always)]
    pub fn as_arrow_function_expression(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, ArrowFunctionExpression>> {
        self.raw
            .as_arrow_function_expression(&ast.inner)
            .map(Key::new)
    }
    #[inline(always)]
    pub fn as_array_expression(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, ArrayExpression>> {
        self.raw.as_array_expression(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_object_expression(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, ObjectExpression>> {
        self.raw.as_object_expression(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_parenthesized_expression(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, ParenthesizedExpression>> {
        self.raw
            .as_parenthesized_expression(&ast.inner)
            .map(Key::new)
    }
    #[inline(always)]
    pub fn as_function(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Function>> {
        self.raw.as_function(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_class(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Class>> {
        self.raw.as_class(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_import_expression(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, ImportExpression>> {
        self.raw.as_import_expression(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_await_expression(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, AwaitExpression>> {
        self.raw.as_await_expression(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_yield_expression(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, YieldExpression>> {
        self.raw.as_yield_expression(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_private_identifier(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, PrivateIdentifier>> {
        self.raw.as_private_identifier(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_as_expression(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsAsExpression>> {
        self.raw.as_ts_as_expression(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_satisfies_expression(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsSatisfiesExpression>> {
        self.raw
            .as_ts_satisfies_expression(&ast.inner)
            .map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_type_assertion(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypeAssertion>> {
        self.raw.as_ts_type_assertion(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_non_null_expression(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsNonNullExpression>> {
        self.raw.as_ts_non_null_expression(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_instantiation_expression(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsInstantiationExpression>> {
        self.raw
            .as_ts_instantiation_expression(&ast.inner)
            .map(Key::new)
    }
    #[inline(always)]
    pub fn as_jsx_element(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, JsxElement>> {
        self.raw.as_jsx_element(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_jsx_fragment(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, JsxFragment>> {
        self.raw.as_jsx_fragment(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, BindingPattern> {
    #[inline(always)]
    pub fn is_binding_identifier(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_binding_identifier(&ast.inner)
    }
    #[inline(always)]
    pub fn is_simple_assignment_target(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_simple_assignment_target(&ast.inner)
    }
    #[inline(always)]
    pub fn is_assignment_pattern(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_assignment_pattern(&ast.inner)
    }
    #[inline(always)]
    pub fn is_binding_rest_element(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_binding_rest_element(&ast.inner)
    }
    #[inline(always)]
    pub fn is_array_pattern(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_array_pattern(&ast.inner)
    }
    #[inline(always)]
    pub fn is_object_pattern(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_object_pattern(&ast.inner)
    }
    #[inline(always)]
    pub fn as_binding_identifier(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, BindingIdentifier>> {
        self.raw.as_binding_identifier(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_simple_assignment_target(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, SimpleAssignmentTarget>> {
        self.raw
            .as_simple_assignment_target(&ast.inner)
            .map(Key::new)
    }
    #[inline(always)]
    pub fn as_assignment_pattern(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, AssignmentPattern>> {
        self.raw.as_assignment_pattern(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_binding_rest_element(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, BindingRestElement>> {
        self.raw.as_binding_rest_element(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_array_pattern(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, ArrayPattern>> {
        self.raw.as_array_pattern(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_object_pattern(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, ObjectPattern>> {
        self.raw.as_object_pattern(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, AssignmentTarget> {
    #[inline(always)]
    pub fn is_simple_assignment_target(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_simple_assignment_target(&ast.inner)
    }
    #[inline(always)]
    pub fn is_array_assignment_target(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_array_assignment_target(&ast.inner)
    }
    #[inline(always)]
    pub fn is_object_assignment_target(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_object_assignment_target(&ast.inner)
    }
    #[inline(always)]
    pub fn as_simple_assignment_target(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, SimpleAssignmentTarget>> {
        self.raw
            .as_simple_assignment_target(&ast.inner)
            .map(Key::new)
    }
    #[inline(always)]
    pub fn as_array_assignment_target(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, ArrayPattern>> {
        self.raw
            .as_array_assignment_target(&ast.inner)
            .map(Key::new)
    }
    #[inline(always)]
    pub fn as_object_assignment_target(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, ObjectPattern>> {
        self.raw
            .as_object_assignment_target(&ast.inner)
            .map(Key::new)
    }
}
impl<'id> Key<'id, SimpleAssignmentTarget> {
    #[inline(always)]
    pub fn is_identifier_reference(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_identifier_reference(&ast.inner)
    }
    #[inline(always)]
    pub fn is_member_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_member_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_as_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_as_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_satisfies_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_satisfies_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_type_assertion(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_type_assertion(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_non_null_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_non_null_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn as_identifier_reference(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, IdentifierReference>> {
        self.raw.as_identifier_reference(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_member_expression(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, MemberExpression>> {
        self.raw.as_member_expression(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_as_expression(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsAsExpression>> {
        self.raw.as_ts_as_expression(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_satisfies_expression(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsSatisfiesExpression>> {
        self.raw
            .as_ts_satisfies_expression(&ast.inner)
            .map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_type_assertion(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypeAssertion>> {
        self.raw.as_ts_type_assertion(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_non_null_expression(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsNonNullExpression>> {
        self.raw.as_ts_non_null_expression(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, PropertyKey> {
    #[inline(always)]
    pub fn is_identifier_name(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_identifier_name(&ast.inner)
    }
    #[inline(always)]
    pub fn is_expr(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_expr(&ast.inner)
    }
    #[inline(always)]
    pub fn as_identifier_name(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, IdentifierName>> {
        self.raw.as_identifier_name(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_expr(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Expr>> {
        self.raw.as_expr(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, ModuleExportName> {
    #[inline(always)]
    pub fn is_identifier_name(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_identifier_name(&ast.inner)
    }
    #[inline(always)]
    pub fn is_string_literal(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_string_literal(&ast.inner)
    }
    #[inline(always)]
    pub fn as_identifier_name(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, IdentifierName>> {
        self.raw.as_identifier_name(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_string_literal(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, StringLiteral>> {
        self.raw.as_string_literal(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, Argument> {
    #[inline(always)]
    pub fn is_expr(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_expr(&ast.inner)
    }
    #[inline(always)]
    pub fn is_spread_element(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_spread_element(&ast.inner)
    }
    #[inline(always)]
    pub fn as_expr(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Expr>> {
        self.raw.as_expr(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_spread_element(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, SpreadElement>> {
        self.raw.as_spread_element(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, ObjectPropertyKind> {
    #[inline(always)]
    pub fn is_object_property(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_object_property(&ast.inner)
    }
    #[inline(always)]
    pub fn is_spread_element(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_spread_element(&ast.inner)
    }
    #[inline(always)]
    pub fn as_object_property(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, ObjectProperty>> {
        self.raw.as_object_property(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_spread_element(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, SpreadElement>> {
        self.raw.as_spread_element(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, ForStatementInit> {
    #[inline(always)]
    pub fn is_variable_declaration(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_variable_declaration(&ast.inner)
    }
    #[inline(always)]
    pub fn is_expr(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_expr(&ast.inner)
    }
    #[inline(always)]
    pub fn as_variable_declaration(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, VariableDeclaration>> {
        self.raw.as_variable_declaration(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_expr(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Expr>> {
        self.raw.as_expr(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, ForStatementLeft> {
    #[inline(always)]
    pub fn is_variable_declaration(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_variable_declaration(&ast.inner)
    }
    #[inline(always)]
    pub fn is_assignment_target(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_assignment_target(&ast.inner)
    }
    #[inline(always)]
    pub fn as_variable_declaration(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, VariableDeclaration>> {
        self.raw.as_variable_declaration(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_assignment_target(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, AssignmentTarget>> {
        self.raw.as_assignment_target(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, ArrowFunctionBody> {
    #[inline(always)]
    pub fn is_function_body(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_function_body(&ast.inner)
    }
    #[inline(always)]
    pub fn is_expr(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_expr(&ast.inner)
    }
    #[inline(always)]
    pub fn as_function_body(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, FunctionBody>> {
        self.raw.as_function_body(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_expr(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Expr>> {
        self.raw.as_expr(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, FormalParameterItem> {
    #[inline(always)]
    pub fn is_formal_parameter(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_formal_parameter(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_parameter_property(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_parameter_property(&ast.inner)
    }
    #[inline(always)]
    pub fn as_formal_parameter(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, FormalParameter>> {
        self.raw.as_formal_parameter(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_parameter_property(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsParameterProperty>> {
        self.raw.as_ts_parameter_property(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, FormalParameterPattern> {
    #[inline(always)]
    pub fn is_binding_identifier(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_binding_identifier(&ast.inner)
    }
    #[inline(always)]
    pub fn is_array_pattern(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_array_pattern(&ast.inner)
    }
    #[inline(always)]
    pub fn is_object_pattern(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_object_pattern(&ast.inner)
    }
    #[inline(always)]
    pub fn as_binding_identifier(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, BindingIdentifier>> {
        self.raw.as_binding_identifier(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_array_pattern(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, ArrayPattern>> {
        self.raw.as_array_pattern(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_object_pattern(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, ObjectPattern>> {
        self.raw.as_object_pattern(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, ClassElement> {
    #[inline(always)]
    pub fn is_method_definition(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_method_definition(&ast.inner)
    }
    #[inline(always)]
    pub fn is_property_definition(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_property_definition(&ast.inner)
    }
    #[inline(always)]
    pub fn is_static_block(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_static_block(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_method_definition(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_method_definition(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_index_signature(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_index_signature(&ast.inner)
    }
    #[inline(always)]
    pub fn as_method_definition(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, MethodDefinition>> {
        self.raw.as_method_definition(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_property_definition(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, PropertyDefinition>> {
        self.raw.as_property_definition(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_static_block(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, StaticBlock>> {
        self.raw.as_static_block(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_method_definition(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsMethodDefinition>> {
        self.raw.as_ts_method_definition(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_index_signature(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsIndexSignature>> {
        self.raw.as_ts_index_signature(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, ImportDeclarationSpecifier> {
    #[inline(always)]
    pub fn is_import_specifier(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_import_specifier(&ast.inner)
    }
    #[inline(always)]
    pub fn is_import_default_specifier(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_import_default_specifier(&ast.inner)
    }
    #[inline(always)]
    pub fn is_import_namespace_specifier(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_import_namespace_specifier(&ast.inner)
    }
    #[inline(always)]
    pub fn as_import_specifier(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, ImportSpecifier>> {
        self.raw.as_import_specifier(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_import_default_specifier(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, ImportDefaultSpecifier>> {
        self.raw
            .as_import_default_specifier(&ast.inner)
            .map(Key::new)
    }
    #[inline(always)]
    pub fn as_import_namespace_specifier(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, ImportNamespaceSpecifier>> {
        self.raw
            .as_import_namespace_specifier(&ast.inner)
            .map(Key::new)
    }
}
impl<'id> Key<'id, ExportDefaultDeclarationKind> {
    #[inline(always)]
    pub fn is_expr(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_expr(&ast.inner)
    }
    #[inline(always)]
    pub fn is_function(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_function(&ast.inner)
    }
    #[inline(always)]
    pub fn is_class(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_class(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_function(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_function(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_interface_declaration(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_interface_declaration(&ast.inner)
    }
    #[inline(always)]
    pub fn as_expr(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Expr>> {
        self.raw.as_expr(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_function(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Function>> {
        self.raw.as_function(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_class(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Class>> {
        self.raw.as_class(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_function(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsFunction>> {
        self.raw.as_ts_function(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_interface_declaration(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsInterfaceDeclaration>> {
        self.raw
            .as_ts_interface_declaration(&ast.inner)
            .map(Key::new)
    }
}
impl<'id> Key<'id, Super> {}
impl<'id> Key<'id, ThisExpression> {}
impl<'id> Key<'id, StringLiteral> {
    #[inline(always)]
    pub fn value(self, ast: &Ast<'_, 'id>) -> Key<'id, AstWtf8> {
        Key::new(self.raw.value(&ast.inner))
    }
    #[inline(always)]
    pub fn raw(self, ast: &Ast<'_, 'id>) -> Key<'id, AstUtf8> {
        Key::new(self.raw.raw(&ast.inner))
    }
    #[inline(always)]
    pub fn set_value(self, ast: &mut Ast<'_, 'id>, value: Key<'id, AstWtf8>) {
        self.raw.set_value(&mut ast.inner, (value).raw);
    }
    #[inline(always)]
    pub fn set_raw(self, ast: &mut Ast<'_, 'id>, raw: Key<'id, AstUtf8>) {
        self.raw.set_raw(&mut ast.inner, (raw).raw);
    }
}
impl<'id> Key<'id, NumericLiteral> {
    #[inline(always)]
    pub fn value(self, ast: &Ast<'_, 'id>) -> f64 {
        self.raw.value(&ast.inner)
    }
    #[inline(always)]
    pub fn raw(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, AstUtf8>> {
        (self.raw.raw(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn set_value(self, ast: &mut Ast<'_, 'id>, value: f64) {
        self.raw.set_value(&mut ast.inner, value);
    }
    #[inline(always)]
    pub fn set_raw(self, ast: &mut Ast<'_, 'id>, raw: Option<Key<'id, AstUtf8>>) {
        self.raw.set_raw(&mut ast.inner, (raw).map(Key::into_raw));
    }
}
impl<'id> Key<'id, BigIntLiteral> {
    #[inline(always)]
    pub fn raw(self, ast: &Ast<'_, 'id>) -> Key<'id, AstUtf8> {
        Key::new(self.raw.raw(&ast.inner))
    }
    #[inline(always)]
    pub fn set_raw(self, ast: &mut Ast<'_, 'id>, raw: Key<'id, AstUtf8>) {
        self.raw.set_raw(&mut ast.inner, (raw).raw);
    }
}
impl<'id> Key<'id, BooleanLiteral> {
    #[inline(always)]
    pub fn value(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.value(&ast.inner)
    }
    #[inline(always)]
    pub fn set_value(self, ast: &mut Ast<'_, 'id>, value: bool) {
        self.raw.set_value(&mut ast.inner, value);
    }
}
impl<'id> Key<'id, NullLiteral> {}
impl<'id> Key<'id, RegExpLiteral> {
    #[inline(always)]
    pub fn pattern(self, ast: &Ast<'_, 'id>) -> Key<'id, AstUtf8> {
        Key::new(self.raw.pattern(&ast.inner))
    }
    #[inline(always)]
    pub fn flags(self, ast: &Ast<'_, 'id>) -> Key<'id, AstUtf8> {
        Key::new(self.raw.flags(&ast.inner))
    }
    #[inline(always)]
    pub fn set_pattern(self, ast: &mut Ast<'_, 'id>, pattern: Key<'id, AstUtf8>) {
        self.raw.set_pattern(&mut ast.inner, (pattern).raw);
    }
    #[inline(always)]
    pub fn set_flags(self, ast: &mut Ast<'_, 'id>, flags: Key<'id, AstUtf8>) {
        self.raw.set_flags(&mut ast.inner, (flags).raw);
    }
}
impl<'id> Key<'id, TemplateLiteral> {
    #[inline(always)]
    pub fn quasis(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<TemplateElement>> {
        Key::new(self.raw.quasis(&ast.inner))
    }
    #[inline(always)]
    pub fn expressions(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<Expr>> {
        Key::new(self.raw.expressions(&ast.inner))
    }
    #[inline(always)]
    pub fn set_quasis(self, ast: &mut Ast<'_, 'id>, quasis: Key<'id, SubRange<TemplateElement>>) {
        self.raw.set_quasis(&mut ast.inner, (quasis).raw);
    }
    #[inline(always)]
    pub fn set_expressions(self, ast: &mut Ast<'_, 'id>, expressions: Key<'id, SubRange<Expr>>) {
        self.raw.set_expressions(&mut ast.inner, (expressions).raw);
    }
}
impl<'id> Key<'id, TemplateElement> {
    #[inline(always)]
    pub fn cooked(self, ast: &Ast<'_, 'id>) -> Key<'id, AstWtf8> {
        Key::new(self.raw.cooked(&ast.inner))
    }
    #[inline(always)]
    pub fn raw(self, ast: &Ast<'_, 'id>) -> Key<'id, AstUtf8> {
        Key::new(self.raw.raw(&ast.inner))
    }
    #[inline(always)]
    pub fn tail(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.tail(&ast.inner)
    }
    #[inline(always)]
    pub fn is_cooked_undefined(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_cooked_undefined(&ast.inner)
    }
    #[inline(always)]
    pub fn set_cooked(self, ast: &mut Ast<'_, 'id>, cooked: Key<'id, AstWtf8>) {
        self.raw.set_cooked(&mut ast.inner, (cooked).raw);
    }
    #[inline(always)]
    pub fn set_raw(self, ast: &mut Ast<'_, 'id>, raw: Key<'id, AstUtf8>) {
        self.raw.set_raw(&mut ast.inner, (raw).raw);
    }
    #[inline(always)]
    pub fn set_tail(self, ast: &mut Ast<'_, 'id>, tail: bool) {
        self.raw.set_tail(&mut ast.inner, tail);
    }
    #[inline(always)]
    pub fn set_is_cooked_undefined(self, ast: &mut Ast<'_, 'id>, is_cooked_undefined: bool) {
        self.raw
            .set_is_cooked_undefined(&mut ast.inner, is_cooked_undefined);
    }
}
impl<'id> Key<'id, IdentifierReference> {
    #[inline(always)]
    pub fn name(self, ast: &Ast<'_, 'id>) -> Key<'id, AstUtf8> {
        Key::new(self.raw.name(&ast.inner))
    }
    #[inline(always)]
    pub fn set_name(self, ast: &mut Ast<'_, 'id>, name: Key<'id, AstUtf8>) {
        self.raw.set_name(&mut ast.inner, (name).raw);
    }
}
impl<'id> Key<'id, PrivateIdentifier> {
    #[inline(always)]
    pub fn name(self, ast: &Ast<'_, 'id>) -> Key<'id, AstUtf8> {
        Key::new(self.raw.name(&ast.inner))
    }
    #[inline(always)]
    pub fn set_name(self, ast: &mut Ast<'_, 'id>, name: Key<'id, AstUtf8>) {
        self.raw.set_name(&mut ast.inner, (name).raw);
    }
}
impl<'id> Key<'id, BindingIdentifier> {
    #[inline(always)]
    pub fn name(self, ast: &Ast<'_, 'id>) -> Key<'id, AstUtf8> {
        Key::new(self.raw.name(&ast.inner))
    }
    #[inline(always)]
    pub fn set_name(self, ast: &mut Ast<'_, 'id>, name: Key<'id, AstUtf8>) {
        self.raw.set_name(&mut ast.inner, (name).raw);
    }
}
impl<'id> Key<'id, IdentifierName> {
    #[inline(always)]
    pub fn name(self, ast: &Ast<'_, 'id>) -> Key<'id, AstUtf8> {
        Key::new(self.raw.name(&ast.inner))
    }
    #[inline(always)]
    pub fn set_name(self, ast: &mut Ast<'_, 'id>, name: Key<'id, AstUtf8>) {
        self.raw.set_name(&mut ast.inner, (name).raw);
    }
}
impl<'id> Key<'id, LabelIdentifier> {
    #[inline(always)]
    pub fn name(self, ast: &Ast<'_, 'id>) -> Key<'id, AstUtf8> {
        Key::new(self.raw.name(&ast.inner))
    }
    #[inline(always)]
    pub fn set_name(self, ast: &mut Ast<'_, 'id>, name: Key<'id, AstUtf8>) {
        self.raw.set_name(&mut ast.inner, (name).raw);
    }
}
impl<'id> Key<'id, AssignmentPattern> {
    #[inline(always)]
    pub fn left(self, ast: &Ast<'_, 'id>) -> Key<'id, BindingPattern> {
        Key::new(self.raw.left(&ast.inner))
    }
    #[inline(always)]
    pub fn right(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.right(&ast.inner))
    }
    #[inline(always)]
    pub fn set_left(self, ast: &mut Ast<'_, 'id>, left: Key<'id, BindingPattern>) {
        self.raw.set_left(&mut ast.inner, (left).raw);
    }
    #[inline(always)]
    pub fn set_right(self, ast: &mut Ast<'_, 'id>, right: Key<'id, Expr>) {
        self.raw.set_right(&mut ast.inner, (right).raw);
    }
}
impl<'id> Key<'id, BindingRestElement> {
    #[inline(always)]
    pub fn argument(self, ast: &Ast<'_, 'id>) -> Key<'id, BindingPattern> {
        Key::new(self.raw.argument(&ast.inner))
    }
    #[inline(always)]
    pub fn set_argument(self, ast: &mut Ast<'_, 'id>, argument: Key<'id, BindingPattern>) {
        self.raw.set_argument(&mut ast.inner, (argument).raw);
    }
}
impl<'id> Key<'id, ArrayPattern> {
    #[inline(always)]
    pub fn elements(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<Option<BindingPattern>>> {
        Key::new(self.raw.elements(&ast.inner))
    }
    #[inline(always)]
    pub fn rest(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, BindingRestElement>> {
        (self.raw.rest(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn set_elements(
        self,
        ast: &mut Ast<'_, 'id>,
        elements: Key<'id, SubRange<Option<BindingPattern>>>,
    ) {
        self.raw.set_elements(&mut ast.inner, (elements).raw);
    }
    #[inline(always)]
    pub fn set_rest(self, ast: &mut Ast<'_, 'id>, rest: Option<Key<'id, BindingRestElement>>) {
        self.raw.set_rest(&mut ast.inner, (rest).map(Key::into_raw));
    }
}
impl<'id> Key<'id, ObjectPattern> {
    #[inline(always)]
    pub fn properties(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<BindingProperty>> {
        Key::new(self.raw.properties(&ast.inner))
    }
    #[inline(always)]
    pub fn rest(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, BindingRestElement>> {
        (self.raw.rest(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn set_properties(
        self,
        ast: &mut Ast<'_, 'id>,
        properties: Key<'id, SubRange<BindingProperty>>,
    ) {
        self.raw.set_properties(&mut ast.inner, (properties).raw);
    }
    #[inline(always)]
    pub fn set_rest(self, ast: &mut Ast<'_, 'id>, rest: Option<Key<'id, BindingRestElement>>) {
        self.raw.set_rest(&mut ast.inner, (rest).map(Key::into_raw));
    }
}
impl<'id> Key<'id, BindingProperty> {
    #[inline(always)]
    pub fn key(self, ast: &Ast<'_, 'id>) -> Key<'id, PropertyKey> {
        Key::new(self.raw.key(&ast.inner))
    }
    #[inline(always)]
    pub fn value(self, ast: &Ast<'_, 'id>) -> Key<'id, BindingPattern> {
        Key::new(self.raw.value(&ast.inner))
    }
    #[inline(always)]
    pub fn shorthand(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.shorthand(&ast.inner)
    }
    #[inline(always)]
    pub fn computed(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.computed(&ast.inner)
    }
    #[inline(always)]
    pub fn set_key(self, ast: &mut Ast<'_, 'id>, key: Key<'id, PropertyKey>) {
        self.raw.set_key(&mut ast.inner, (key).raw);
    }
    #[inline(always)]
    pub fn set_value(self, ast: &mut Ast<'_, 'id>, value: Key<'id, BindingPattern>) {
        self.raw.set_value(&mut ast.inner, (value).raw);
    }
    #[inline(always)]
    pub fn set_shorthand(self, ast: &mut Ast<'_, 'id>, shorthand: bool) {
        self.raw.set_shorthand(&mut ast.inner, shorthand);
    }
    #[inline(always)]
    pub fn set_computed(self, ast: &mut Ast<'_, 'id>, computed: bool) {
        self.raw.set_computed(&mut ast.inner, computed);
    }
}
impl<'id> Key<'id, BinaryExpression> {
    #[inline(always)]
    pub fn left(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.left(&ast.inner))
    }
    #[inline(always)]
    pub fn right(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.right(&ast.inner))
    }
    #[inline(always)]
    pub fn operator(self, ast: &Ast<'_, 'id>) -> BinaryOperator {
        self.raw.operator(&ast.inner)
    }
    #[inline(always)]
    pub fn set_left(self, ast: &mut Ast<'_, 'id>, left: Key<'id, Expr>) {
        self.raw.set_left(&mut ast.inner, (left).raw);
    }
    #[inline(always)]
    pub fn set_right(self, ast: &mut Ast<'_, 'id>, right: Key<'id, Expr>) {
        self.raw.set_right(&mut ast.inner, (right).raw);
    }
    #[inline(always)]
    pub fn set_operator(self, ast: &mut Ast<'_, 'id>, operator: BinaryOperator) {
        self.raw.set_operator(&mut ast.inner, operator);
    }
}
impl<'id> Key<'id, LogicalExpression> {
    #[inline(always)]
    pub fn left(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.left(&ast.inner))
    }
    #[inline(always)]
    pub fn right(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.right(&ast.inner))
    }
    #[inline(always)]
    pub fn operator(self, ast: &Ast<'_, 'id>) -> LogicalOperator {
        self.raw.operator(&ast.inner)
    }
    #[inline(always)]
    pub fn set_left(self, ast: &mut Ast<'_, 'id>, left: Key<'id, Expr>) {
        self.raw.set_left(&mut ast.inner, (left).raw);
    }
    #[inline(always)]
    pub fn set_right(self, ast: &mut Ast<'_, 'id>, right: Key<'id, Expr>) {
        self.raw.set_right(&mut ast.inner, (right).raw);
    }
    #[inline(always)]
    pub fn set_operator(self, ast: &mut Ast<'_, 'id>, operator: LogicalOperator) {
        self.raw.set_operator(&mut ast.inner, operator);
    }
}
impl<'id> Key<'id, ConditionalExpression> {
    #[inline(always)]
    pub fn test(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.test(&ast.inner))
    }
    #[inline(always)]
    pub fn consequent(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.consequent(&ast.inner))
    }
    #[inline(always)]
    pub fn alternate(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.alternate(&ast.inner))
    }
    #[inline(always)]
    pub fn set_test(self, ast: &mut Ast<'_, 'id>, test: Key<'id, Expr>) {
        self.raw.set_test(&mut ast.inner, (test).raw);
    }
    #[inline(always)]
    pub fn set_consequent(self, ast: &mut Ast<'_, 'id>, consequent: Key<'id, Expr>) {
        self.raw.set_consequent(&mut ast.inner, (consequent).raw);
    }
    #[inline(always)]
    pub fn set_alternate(self, ast: &mut Ast<'_, 'id>, alternate: Key<'id, Expr>) {
        self.raw.set_alternate(&mut ast.inner, (alternate).raw);
    }
}
impl<'id> Key<'id, UnaryExpression> {
    #[inline(always)]
    pub fn argument(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.argument(&ast.inner))
    }
    #[inline(always)]
    pub fn operator(self, ast: &Ast<'_, 'id>) -> UnaryOperator {
        self.raw.operator(&ast.inner)
    }
    #[inline(always)]
    pub fn set_argument(self, ast: &mut Ast<'_, 'id>, argument: Key<'id, Expr>) {
        self.raw.set_argument(&mut ast.inner, (argument).raw);
    }
    #[inline(always)]
    pub fn set_operator(self, ast: &mut Ast<'_, 'id>, operator: UnaryOperator) {
        self.raw.set_operator(&mut ast.inner, operator);
    }
}
impl<'id> Key<'id, UpdateExpression> {
    #[inline(always)]
    pub fn argument(self, ast: &Ast<'_, 'id>) -> Key<'id, SimpleAssignmentTarget> {
        Key::new(self.raw.argument(&ast.inner))
    }
    #[inline(always)]
    pub fn operator(self, ast: &Ast<'_, 'id>) -> UpdateOperator {
        self.raw.operator(&ast.inner)
    }
    #[inline(always)]
    pub fn prefix(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.prefix(&ast.inner)
    }
    #[inline(always)]
    pub fn set_argument(self, ast: &mut Ast<'_, 'id>, argument: Key<'id, SimpleAssignmentTarget>) {
        self.raw.set_argument(&mut ast.inner, (argument).raw);
    }
    #[inline(always)]
    pub fn set_operator(self, ast: &mut Ast<'_, 'id>, operator: UpdateOperator) {
        self.raw.set_operator(&mut ast.inner, operator);
    }
    #[inline(always)]
    pub fn set_prefix(self, ast: &mut Ast<'_, 'id>, prefix: bool) {
        self.raw.set_prefix(&mut ast.inner, prefix);
    }
}
impl<'id> Key<'id, AssignmentExpression> {
    #[inline(always)]
    pub fn left(self, ast: &Ast<'_, 'id>) -> Key<'id, AssignmentTarget> {
        Key::new(self.raw.left(&ast.inner))
    }
    #[inline(always)]
    pub fn right(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.right(&ast.inner))
    }
    #[inline(always)]
    pub fn operator(self, ast: &Ast<'_, 'id>) -> AssignmentOperator {
        self.raw.operator(&ast.inner)
    }
    #[inline(always)]
    pub fn set_left(self, ast: &mut Ast<'_, 'id>, left: Key<'id, AssignmentTarget>) {
        self.raw.set_left(&mut ast.inner, (left).raw);
    }
    #[inline(always)]
    pub fn set_right(self, ast: &mut Ast<'_, 'id>, right: Key<'id, Expr>) {
        self.raw.set_right(&mut ast.inner, (right).raw);
    }
    #[inline(always)]
    pub fn set_operator(self, ast: &mut Ast<'_, 'id>, operator: AssignmentOperator) {
        self.raw.set_operator(&mut ast.inner, operator);
    }
}
impl<'id> Key<'id, VariableDeclaration> {
    #[inline(always)]
    pub fn kind(self, ast: &Ast<'_, 'id>) -> VariableKind {
        self.raw.kind(&ast.inner)
    }
    #[inline(always)]
    pub fn declarators(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<VariableDeclarator>> {
        Key::new(self.raw.declarators(&ast.inner))
    }
    #[inline(always)]
    pub fn declare(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.declare(&ast.inner)
    }
    #[inline(always)]
    pub fn set_kind(self, ast: &mut Ast<'_, 'id>, kind: VariableKind) {
        self.raw.set_kind(&mut ast.inner, kind);
    }
    #[inline(always)]
    pub fn set_declarators(
        self,
        ast: &mut Ast<'_, 'id>,
        declarators: Key<'id, SubRange<VariableDeclarator>>,
    ) {
        self.raw.set_declarators(&mut ast.inner, (declarators).raw);
    }
    #[inline(always)]
    pub fn set_declare(self, ast: &mut Ast<'_, 'id>, declare: bool) {
        self.raw.set_declare(&mut ast.inner, declare);
    }
}
impl<'id> Key<'id, VariableDeclarator> {
    #[inline(always)]
    pub fn id(self, ast: &Ast<'_, 'id>) -> Key<'id, BindingPattern> {
        Key::new(self.raw.id(&ast.inner))
    }
    #[inline(always)]
    pub fn type_annotation(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypeAnnotation>> {
        (self.raw.type_annotation(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn init(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Expr>> {
        (self.raw.init(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn definite(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.definite(&ast.inner)
    }
    #[inline(always)]
    pub fn set_id(self, ast: &mut Ast<'_, 'id>, id: Key<'id, BindingPattern>) {
        self.raw.set_id(&mut ast.inner, (id).raw);
    }
    #[inline(always)]
    pub fn set_type_annotation(
        self,
        ast: &mut Ast<'_, 'id>,
        type_annotation: Option<Key<'id, TsTypeAnnotation>>,
    ) {
        self.raw
            .set_type_annotation(&mut ast.inner, (type_annotation).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_init(self, ast: &mut Ast<'_, 'id>, init: Option<Key<'id, Expr>>) {
        self.raw.set_init(&mut ast.inner, (init).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_definite(self, ast: &mut Ast<'_, 'id>, definite: bool) {
        self.raw.set_definite(&mut ast.inner, definite);
    }
}
impl<'id> Key<'id, IfStatement> {
    #[inline(always)]
    pub fn test(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.test(&ast.inner))
    }
    #[inline(always)]
    pub fn consequent(self, ast: &Ast<'_, 'id>) -> Key<'id, Stmt> {
        Key::new(self.raw.consequent(&ast.inner))
    }
    #[inline(always)]
    pub fn alternate(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Stmt>> {
        (self.raw.alternate(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn set_test(self, ast: &mut Ast<'_, 'id>, test: Key<'id, Expr>) {
        self.raw.set_test(&mut ast.inner, (test).raw);
    }
    #[inline(always)]
    pub fn set_consequent(self, ast: &mut Ast<'_, 'id>, consequent: Key<'id, Stmt>) {
        self.raw.set_consequent(&mut ast.inner, (consequent).raw);
    }
    #[inline(always)]
    pub fn set_alternate(self, ast: &mut Ast<'_, 'id>, alternate: Option<Key<'id, Stmt>>) {
        self.raw
            .set_alternate(&mut ast.inner, (alternate).map(Key::into_raw));
    }
}
impl<'id> Key<'id, SwitchStatement> {
    #[inline(always)]
    pub fn discriminant(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.discriminant(&ast.inner))
    }
    #[inline(always)]
    pub fn cases(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<SwitchCase>> {
        Key::new(self.raw.cases(&ast.inner))
    }
    #[inline(always)]
    pub fn set_discriminant(self, ast: &mut Ast<'_, 'id>, discriminant: Key<'id, Expr>) {
        self.raw
            .set_discriminant(&mut ast.inner, (discriminant).raw);
    }
    #[inline(always)]
    pub fn set_cases(self, ast: &mut Ast<'_, 'id>, cases: Key<'id, SubRange<SwitchCase>>) {
        self.raw.set_cases(&mut ast.inner, (cases).raw);
    }
}
impl<'id> Key<'id, SwitchCase> {
    #[inline(always)]
    pub fn test(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Expr>> {
        (self.raw.test(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn consequent(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<Stmt>> {
        Key::new(self.raw.consequent(&ast.inner))
    }
    #[inline(always)]
    pub fn set_test(self, ast: &mut Ast<'_, 'id>, test: Option<Key<'id, Expr>>) {
        self.raw.set_test(&mut ast.inner, (test).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_consequent(self, ast: &mut Ast<'_, 'id>, consequent: Key<'id, SubRange<Stmt>>) {
        self.raw.set_consequent(&mut ast.inner, (consequent).raw);
    }
}
impl<'id> Key<'id, ForStatement> {
    #[inline(always)]
    pub fn init(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, ForStatementInit>> {
        (self.raw.init(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn test(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Expr>> {
        (self.raw.test(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn update(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Expr>> {
        (self.raw.update(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn body(self, ast: &Ast<'_, 'id>) -> Key<'id, Stmt> {
        Key::new(self.raw.body(&ast.inner))
    }
    #[inline(always)]
    pub fn set_init(self, ast: &mut Ast<'_, 'id>, init: Option<Key<'id, ForStatementInit>>) {
        self.raw.set_init(&mut ast.inner, (init).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_test(self, ast: &mut Ast<'_, 'id>, test: Option<Key<'id, Expr>>) {
        self.raw.set_test(&mut ast.inner, (test).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_update(self, ast: &mut Ast<'_, 'id>, update: Option<Key<'id, Expr>>) {
        self.raw
            .set_update(&mut ast.inner, (update).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_body(self, ast: &mut Ast<'_, 'id>, body: Key<'id, Stmt>) {
        self.raw.set_body(&mut ast.inner, (body).raw);
    }
}
impl<'id> Key<'id, ForInStatement> {
    #[inline(always)]
    pub fn left(self, ast: &Ast<'_, 'id>) -> Key<'id, ForStatementLeft> {
        Key::new(self.raw.left(&ast.inner))
    }
    #[inline(always)]
    pub fn right(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.right(&ast.inner))
    }
    #[inline(always)]
    pub fn body(self, ast: &Ast<'_, 'id>) -> Key<'id, Stmt> {
        Key::new(self.raw.body(&ast.inner))
    }
    #[inline(always)]
    pub fn set_left(self, ast: &mut Ast<'_, 'id>, left: Key<'id, ForStatementLeft>) {
        self.raw.set_left(&mut ast.inner, (left).raw);
    }
    #[inline(always)]
    pub fn set_right(self, ast: &mut Ast<'_, 'id>, right: Key<'id, Expr>) {
        self.raw.set_right(&mut ast.inner, (right).raw);
    }
    #[inline(always)]
    pub fn set_body(self, ast: &mut Ast<'_, 'id>, body: Key<'id, Stmt>) {
        self.raw.set_body(&mut ast.inner, (body).raw);
    }
}
impl<'id> Key<'id, ForOfStatement> {
    #[inline(always)]
    pub fn left(self, ast: &Ast<'_, 'id>) -> Key<'id, ForStatementLeft> {
        Key::new(self.raw.left(&ast.inner))
    }
    #[inline(always)]
    pub fn right(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.right(&ast.inner))
    }
    #[inline(always)]
    pub fn body(self, ast: &Ast<'_, 'id>) -> Key<'id, Stmt> {
        Key::new(self.raw.body(&ast.inner))
    }
    #[inline(always)]
    pub fn r#await(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.r#await(&ast.inner)
    }
    #[inline(always)]
    pub fn set_left(self, ast: &mut Ast<'_, 'id>, left: Key<'id, ForStatementLeft>) {
        self.raw.set_left(&mut ast.inner, (left).raw);
    }
    #[inline(always)]
    pub fn set_right(self, ast: &mut Ast<'_, 'id>, right: Key<'id, Expr>) {
        self.raw.set_right(&mut ast.inner, (right).raw);
    }
    #[inline(always)]
    pub fn set_body(self, ast: &mut Ast<'_, 'id>, body: Key<'id, Stmt>) {
        self.raw.set_body(&mut ast.inner, (body).raw);
    }
    #[inline(always)]
    pub fn set_await(self, ast: &mut Ast<'_, 'id>, r#await: bool) {
        self.raw.set_await(&mut ast.inner, r#await);
    }
}
impl<'id> Key<'id, TryStatement> {
    #[inline(always)]
    pub fn block(self, ast: &Ast<'_, 'id>) -> Key<'id, BlockStatement> {
        Key::new(self.raw.block(&ast.inner))
    }
    #[inline(always)]
    pub fn handler(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, CatchClause>> {
        (self.raw.handler(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn finalizer(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, BlockStatement>> {
        (self.raw.finalizer(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn set_block(self, ast: &mut Ast<'_, 'id>, block: Key<'id, BlockStatement>) {
        self.raw.set_block(&mut ast.inner, (block).raw);
    }
    #[inline(always)]
    pub fn set_handler(self, ast: &mut Ast<'_, 'id>, handler: Option<Key<'id, CatchClause>>) {
        self.raw
            .set_handler(&mut ast.inner, (handler).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_finalizer(
        self,
        ast: &mut Ast<'_, 'id>,
        finalizer: Option<Key<'id, BlockStatement>>,
    ) {
        self.raw
            .set_finalizer(&mut ast.inner, (finalizer).map(Key::into_raw));
    }
}
impl<'id> Key<'id, CatchClause> {
    #[inline(always)]
    pub fn param(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, BindingPattern>> {
        (self.raw.param(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn type_annotation(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypeAnnotation>> {
        (self.raw.type_annotation(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn body(self, ast: &Ast<'_, 'id>) -> Key<'id, BlockStatement> {
        Key::new(self.raw.body(&ast.inner))
    }
    #[inline(always)]
    pub fn set_param(self, ast: &mut Ast<'_, 'id>, param: Option<Key<'id, BindingPattern>>) {
        self.raw
            .set_param(&mut ast.inner, (param).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_type_annotation(
        self,
        ast: &mut Ast<'_, 'id>,
        type_annotation: Option<Key<'id, TsTypeAnnotation>>,
    ) {
        self.raw
            .set_type_annotation(&mut ast.inner, (type_annotation).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_body(self, ast: &mut Ast<'_, 'id>, body: Key<'id, BlockStatement>) {
        self.raw.set_body(&mut ast.inner, (body).raw);
    }
}
impl<'id> Key<'id, BreakStatement> {
    #[inline(always)]
    pub fn label(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, LabelIdentifier>> {
        (self.raw.label(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn set_label(self, ast: &mut Ast<'_, 'id>, label: Option<Key<'id, LabelIdentifier>>) {
        self.raw
            .set_label(&mut ast.inner, (label).map(Key::into_raw));
    }
}
impl<'id> Key<'id, ContinueStatement> {
    #[inline(always)]
    pub fn label(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, LabelIdentifier>> {
        (self.raw.label(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn set_label(self, ast: &mut Ast<'_, 'id>, label: Option<Key<'id, LabelIdentifier>>) {
        self.raw
            .set_label(&mut ast.inner, (label).map(Key::into_raw));
    }
}
impl<'id> Key<'id, LabeledStatement> {
    #[inline(always)]
    pub fn label(self, ast: &Ast<'_, 'id>) -> Key<'id, LabelIdentifier> {
        Key::new(self.raw.label(&ast.inner))
    }
    #[inline(always)]
    pub fn body(self, ast: &Ast<'_, 'id>) -> Key<'id, Stmt> {
        Key::new(self.raw.body(&ast.inner))
    }
    #[inline(always)]
    pub fn set_label(self, ast: &mut Ast<'_, 'id>, label: Key<'id, LabelIdentifier>) {
        self.raw.set_label(&mut ast.inner, (label).raw);
    }
    #[inline(always)]
    pub fn set_body(self, ast: &mut Ast<'_, 'id>, body: Key<'id, Stmt>) {
        self.raw.set_body(&mut ast.inner, (body).raw);
    }
}
impl<'id> Key<'id, ExpressionStatement> {
    #[inline(always)]
    pub fn expression(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.expression(&ast.inner))
    }
    #[inline(always)]
    pub fn set_expression(self, ast: &mut Ast<'_, 'id>, expression: Key<'id, Expr>) {
        self.raw.set_expression(&mut ast.inner, (expression).raw);
    }
}
impl<'id> Key<'id, ReturnStatement> {
    #[inline(always)]
    pub fn argument(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Expr>> {
        (self.raw.argument(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn set_argument(self, ast: &mut Ast<'_, 'id>, argument: Option<Key<'id, Expr>>) {
        self.raw
            .set_argument(&mut ast.inner, (argument).map(Key::into_raw));
    }
}
impl<'id> Key<'id, ThrowStatement> {
    #[inline(always)]
    pub fn argument(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.argument(&ast.inner))
    }
    #[inline(always)]
    pub fn set_argument(self, ast: &mut Ast<'_, 'id>, argument: Key<'id, Expr>) {
        self.raw.set_argument(&mut ast.inner, (argument).raw);
    }
}
impl<'id> Key<'id, DebuggerStatement> {}
impl<'id> Key<'id, EmptyStatement> {}
impl<'id> Key<'id, Directive> {
    #[inline(always)]
    pub fn expression(self, ast: &Ast<'_, 'id>) -> Key<'id, StringLiteral> {
        Key::new(self.raw.expression(&ast.inner))
    }
    #[inline(always)]
    pub fn value(self, ast: &Ast<'_, 'id>) -> Key<'id, AstUtf8> {
        Key::new(self.raw.value(&ast.inner))
    }
    #[inline(always)]
    pub fn set_expression(self, ast: &mut Ast<'_, 'id>, expression: Key<'id, StringLiteral>) {
        self.raw.set_expression(&mut ast.inner, (expression).raw);
    }
    #[inline(always)]
    pub fn set_value(self, ast: &mut Ast<'_, 'id>, value: Key<'id, AstUtf8>) {
        self.raw.set_value(&mut ast.inner, (value).raw);
    }
}
impl<'id> Key<'id, Decorator> {
    #[inline(always)]
    pub fn expression(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.expression(&ast.inner))
    }
    #[inline(always)]
    pub fn set_expression(self, ast: &mut Ast<'_, 'id>, expression: Key<'id, Expr>) {
        self.raw.set_expression(&mut ast.inner, (expression).raw);
    }
}
impl<'id> Key<'id, Class> {
    #[inline(always)]
    pub fn class_type(self, ast: &Ast<'_, 'id>) -> ClassType {
        self.raw.class_type(&ast.inner)
    }
    #[inline(always)]
    pub fn decorators(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<Decorator>> {
        Key::new(self.raw.decorators(&ast.inner))
    }
    #[inline(always)]
    pub fn id(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, BindingIdentifier>> {
        (self.raw.id(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn type_parameters(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsTypeParameterDeclaration>> {
        (self.raw.type_parameters(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn super_class(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Expr>> {
        (self.raw.super_class(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn super_type_arguments(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsTypeParameterInstantiation>> {
        (self.raw.super_type_arguments(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn implements(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<TsClassImplements>> {
        Key::new(self.raw.implements(&ast.inner))
    }
    #[inline(always)]
    pub fn body(self, ast: &Ast<'_, 'id>) -> Key<'id, ClassBody> {
        Key::new(self.raw.body(&ast.inner))
    }
    #[inline(always)]
    pub fn r#abstract(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.r#abstract(&ast.inner)
    }
    #[inline(always)]
    pub fn declare(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.declare(&ast.inner)
    }
    #[inline(always)]
    pub fn set_class_type(self, ast: &mut Ast<'_, 'id>, class_type: ClassType) {
        self.raw.set_class_type(&mut ast.inner, class_type);
    }
    #[inline(always)]
    pub fn set_decorators(self, ast: &mut Ast<'_, 'id>, decorators: Key<'id, SubRange<Decorator>>) {
        self.raw.set_decorators(&mut ast.inner, (decorators).raw);
    }
    #[inline(always)]
    pub fn set_id(self, ast: &mut Ast<'_, 'id>, id: Option<Key<'id, BindingIdentifier>>) {
        self.raw.set_id(&mut ast.inner, (id).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_type_parameters(
        self,
        ast: &mut Ast<'_, 'id>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
    ) {
        self.raw
            .set_type_parameters(&mut ast.inner, (type_parameters).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_super_class(self, ast: &mut Ast<'_, 'id>, super_class: Option<Key<'id, Expr>>) {
        self.raw
            .set_super_class(&mut ast.inner, (super_class).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_super_type_arguments(
        self,
        ast: &mut Ast<'_, 'id>,
        super_type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
    ) {
        self.raw
            .set_super_type_arguments(&mut ast.inner, (super_type_arguments).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_implements(
        self,
        ast: &mut Ast<'_, 'id>,
        implements: Key<'id, SubRange<TsClassImplements>>,
    ) {
        self.raw.set_implements(&mut ast.inner, (implements).raw);
    }
    #[inline(always)]
    pub fn set_body(self, ast: &mut Ast<'_, 'id>, body: Key<'id, ClassBody>) {
        self.raw.set_body(&mut ast.inner, (body).raw);
    }
    #[inline(always)]
    pub fn set_abstract(self, ast: &mut Ast<'_, 'id>, r#abstract: bool) {
        self.raw.set_abstract(&mut ast.inner, r#abstract);
    }
    #[inline(always)]
    pub fn set_declare(self, ast: &mut Ast<'_, 'id>, declare: bool) {
        self.raw.set_declare(&mut ast.inner, declare);
    }
}
impl<'id> Key<'id, ClassBody> {
    #[inline(always)]
    pub fn body(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<ClassElement>> {
        Key::new(self.raw.body(&ast.inner))
    }
    #[inline(always)]
    pub fn set_body(self, ast: &mut Ast<'_, 'id>, body: Key<'id, SubRange<ClassElement>>) {
        self.raw.set_body(&mut ast.inner, (body).raw);
    }
}
impl<'id> Key<'id, MethodDefinition> {
    #[inline(always)]
    pub fn decorators(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<Decorator>> {
        Key::new(self.raw.decorators(&ast.inner))
    }
    #[inline(always)]
    pub fn key(self, ast: &Ast<'_, 'id>) -> Key<'id, PropertyKey> {
        Key::new(self.raw.key(&ast.inner))
    }
    #[inline(always)]
    pub fn value(self, ast: &Ast<'_, 'id>) -> Key<'id, Function> {
        Key::new(self.raw.value(&ast.inner))
    }
    #[inline(always)]
    pub fn kind(self, ast: &Ast<'_, 'id>) -> MethodDefinitionKind {
        self.raw.kind(&ast.inner)
    }
    #[inline(always)]
    pub fn computed(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.computed(&ast.inner)
    }
    #[inline(always)]
    pub fn r#static(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.r#static(&ast.inner)
    }
    #[inline(always)]
    pub fn r#override(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.r#override(&ast.inner)
    }
    #[inline(always)]
    pub fn optional(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.optional(&ast.inner)
    }
    #[inline(always)]
    pub fn r#abstract(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.r#abstract(&ast.inner)
    }
    #[inline(always)]
    pub fn accessibility(self, ast: &Ast<'_, 'id>) -> Accessibility {
        self.raw.accessibility(&ast.inner)
    }
    #[inline(always)]
    pub fn set_decorators(self, ast: &mut Ast<'_, 'id>, decorators: Key<'id, SubRange<Decorator>>) {
        self.raw.set_decorators(&mut ast.inner, (decorators).raw);
    }
    #[inline(always)]
    pub fn set_key(self, ast: &mut Ast<'_, 'id>, key: Key<'id, PropertyKey>) {
        self.raw.set_key(&mut ast.inner, (key).raw);
    }
    #[inline(always)]
    pub fn set_value(self, ast: &mut Ast<'_, 'id>, value: Key<'id, Function>) {
        self.raw.set_value(&mut ast.inner, (value).raw);
    }
    #[inline(always)]
    pub fn set_kind(self, ast: &mut Ast<'_, 'id>, kind: MethodDefinitionKind) {
        self.raw.set_kind(&mut ast.inner, kind);
    }
    #[inline(always)]
    pub fn set_computed(self, ast: &mut Ast<'_, 'id>, computed: bool) {
        self.raw.set_computed(&mut ast.inner, computed);
    }
    #[inline(always)]
    pub fn set_static(self, ast: &mut Ast<'_, 'id>, r#static: bool) {
        self.raw.set_static(&mut ast.inner, r#static);
    }
    #[inline(always)]
    pub fn set_override(self, ast: &mut Ast<'_, 'id>, r#override: bool) {
        self.raw.set_override(&mut ast.inner, r#override);
    }
    #[inline(always)]
    pub fn set_optional(self, ast: &mut Ast<'_, 'id>, optional: bool) {
        self.raw.set_optional(&mut ast.inner, optional);
    }
    #[inline(always)]
    pub fn set_abstract(self, ast: &mut Ast<'_, 'id>, r#abstract: bool) {
        self.raw.set_abstract(&mut ast.inner, r#abstract);
    }
    #[inline(always)]
    pub fn set_accessibility(self, ast: &mut Ast<'_, 'id>, accessibility: Accessibility) {
        self.raw.set_accessibility(&mut ast.inner, accessibility);
    }
}
impl<'id> Key<'id, PropertyDefinition> {
    #[inline(always)]
    pub fn decorators(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<Decorator>> {
        Key::new(self.raw.decorators(&ast.inner))
    }
    #[inline(always)]
    pub fn key(self, ast: &Ast<'_, 'id>) -> Key<'id, PropertyKey> {
        Key::new(self.raw.key(&ast.inner))
    }
    #[inline(always)]
    pub fn type_annotation(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypeAnnotation>> {
        (self.raw.type_annotation(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn value(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Expr>> {
        (self.raw.value(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn computed(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.computed(&ast.inner)
    }
    #[inline(always)]
    pub fn r#static(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.r#static(&ast.inner)
    }
    #[inline(always)]
    pub fn accessor(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.accessor(&ast.inner)
    }
    #[inline(always)]
    pub fn declare(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.declare(&ast.inner)
    }
    #[inline(always)]
    pub fn r#override(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.r#override(&ast.inner)
    }
    #[inline(always)]
    pub fn optional(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.optional(&ast.inner)
    }
    #[inline(always)]
    pub fn definite(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.definite(&ast.inner)
    }
    #[inline(always)]
    pub fn readonly(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.readonly(&ast.inner)
    }
    #[inline(always)]
    pub fn r#abstract(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.r#abstract(&ast.inner)
    }
    #[inline(always)]
    pub fn accessibility(self, ast: &Ast<'_, 'id>) -> Accessibility {
        self.raw.accessibility(&ast.inner)
    }
    #[inline(always)]
    pub fn set_decorators(self, ast: &mut Ast<'_, 'id>, decorators: Key<'id, SubRange<Decorator>>) {
        self.raw.set_decorators(&mut ast.inner, (decorators).raw);
    }
    #[inline(always)]
    pub fn set_key(self, ast: &mut Ast<'_, 'id>, key: Key<'id, PropertyKey>) {
        self.raw.set_key(&mut ast.inner, (key).raw);
    }
    #[inline(always)]
    pub fn set_type_annotation(
        self,
        ast: &mut Ast<'_, 'id>,
        type_annotation: Option<Key<'id, TsTypeAnnotation>>,
    ) {
        self.raw
            .set_type_annotation(&mut ast.inner, (type_annotation).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_value(self, ast: &mut Ast<'_, 'id>, value: Option<Key<'id, Expr>>) {
        self.raw
            .set_value(&mut ast.inner, (value).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_computed(self, ast: &mut Ast<'_, 'id>, computed: bool) {
        self.raw.set_computed(&mut ast.inner, computed);
    }
    #[inline(always)]
    pub fn set_static(self, ast: &mut Ast<'_, 'id>, r#static: bool) {
        self.raw.set_static(&mut ast.inner, r#static);
    }
    #[inline(always)]
    pub fn set_accessor(self, ast: &mut Ast<'_, 'id>, accessor: bool) {
        self.raw.set_accessor(&mut ast.inner, accessor);
    }
    #[inline(always)]
    pub fn set_declare(self, ast: &mut Ast<'_, 'id>, declare: bool) {
        self.raw.set_declare(&mut ast.inner, declare);
    }
    #[inline(always)]
    pub fn set_override(self, ast: &mut Ast<'_, 'id>, r#override: bool) {
        self.raw.set_override(&mut ast.inner, r#override);
    }
    #[inline(always)]
    pub fn set_optional(self, ast: &mut Ast<'_, 'id>, optional: bool) {
        self.raw.set_optional(&mut ast.inner, optional);
    }
    #[inline(always)]
    pub fn set_definite(self, ast: &mut Ast<'_, 'id>, definite: bool) {
        self.raw.set_definite(&mut ast.inner, definite);
    }
    #[inline(always)]
    pub fn set_readonly(self, ast: &mut Ast<'_, 'id>, readonly: bool) {
        self.raw.set_readonly(&mut ast.inner, readonly);
    }
    #[inline(always)]
    pub fn set_abstract(self, ast: &mut Ast<'_, 'id>, r#abstract: bool) {
        self.raw.set_abstract(&mut ast.inner, r#abstract);
    }
    #[inline(always)]
    pub fn set_accessibility(self, ast: &mut Ast<'_, 'id>, accessibility: Accessibility) {
        self.raw.set_accessibility(&mut ast.inner, accessibility);
    }
}
impl<'id> Key<'id, StaticBlock> {
    #[inline(always)]
    pub fn body(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<Stmt>> {
        Key::new(self.raw.body(&ast.inner))
    }
    #[inline(always)]
    pub fn set_body(self, ast: &mut Ast<'_, 'id>, body: Key<'id, SubRange<Stmt>>) {
        self.raw.set_body(&mut ast.inner, (body).raw);
    }
}
impl<'id> Key<'id, Function> {
    #[inline(always)]
    pub fn function_type(self, ast: &Ast<'_, 'id>) -> FunctionType {
        self.raw.function_type(&ast.inner)
    }
    #[inline(always)]
    pub fn id(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, BindingIdentifier>> {
        (self.raw.id(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn type_parameters(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsTypeParameterDeclaration>> {
        (self.raw.type_parameters(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn this_param(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsThisParameter>> {
        (self.raw.this_param(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn params(self, ast: &Ast<'_, 'id>) -> Key<'id, FormalParameters> {
        Key::new(self.raw.params(&ast.inner))
    }
    #[inline(always)]
    pub fn return_type(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypeAnnotation>> {
        (self.raw.return_type(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn body(self, ast: &Ast<'_, 'id>) -> Key<'id, FunctionBody> {
        Key::new(self.raw.body(&ast.inner))
    }
    #[inline(always)]
    pub fn generator(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.generator(&ast.inner)
    }
    #[inline(always)]
    pub fn r#async(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.r#async(&ast.inner)
    }
    #[inline(always)]
    pub fn set_function_type(self, ast: &mut Ast<'_, 'id>, function_type: FunctionType) {
        self.raw.set_function_type(&mut ast.inner, function_type);
    }
    #[inline(always)]
    pub fn set_id(self, ast: &mut Ast<'_, 'id>, id: Option<Key<'id, BindingIdentifier>>) {
        self.raw.set_id(&mut ast.inner, (id).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_type_parameters(
        self,
        ast: &mut Ast<'_, 'id>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
    ) {
        self.raw
            .set_type_parameters(&mut ast.inner, (type_parameters).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_this_param(
        self,
        ast: &mut Ast<'_, 'id>,
        this_param: Option<Key<'id, TsThisParameter>>,
    ) {
        self.raw
            .set_this_param(&mut ast.inner, (this_param).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_params(self, ast: &mut Ast<'_, 'id>, params: Key<'id, FormalParameters>) {
        self.raw.set_params(&mut ast.inner, (params).raw);
    }
    #[inline(always)]
    pub fn set_return_type(
        self,
        ast: &mut Ast<'_, 'id>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
    ) {
        self.raw
            .set_return_type(&mut ast.inner, (return_type).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_body(self, ast: &mut Ast<'_, 'id>, body: Key<'id, FunctionBody>) {
        self.raw.set_body(&mut ast.inner, (body).raw);
    }
    #[inline(always)]
    pub fn set_generator(self, ast: &mut Ast<'_, 'id>, generator: bool) {
        self.raw.set_generator(&mut ast.inner, generator);
    }
    #[inline(always)]
    pub fn set_async(self, ast: &mut Ast<'_, 'id>, r#async: bool) {
        self.raw.set_async(&mut ast.inner, r#async);
    }
}
impl<'id> Key<'id, FunctionBody> {
    #[inline(always)]
    pub fn directives(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<Directive>> {
        Key::new(self.raw.directives(&ast.inner))
    }
    #[inline(always)]
    pub fn body(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<Stmt>> {
        Key::new(self.raw.body(&ast.inner))
    }
    #[inline(always)]
    pub fn set_directives(self, ast: &mut Ast<'_, 'id>, directives: Key<'id, SubRange<Directive>>) {
        self.raw.set_directives(&mut ast.inner, (directives).raw);
    }
    #[inline(always)]
    pub fn set_body(self, ast: &mut Ast<'_, 'id>, body: Key<'id, SubRange<Stmt>>) {
        self.raw.set_body(&mut ast.inner, (body).raw);
    }
}
impl<'id> Key<'id, BlockStatement> {
    #[inline(always)]
    pub fn body(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<Stmt>> {
        Key::new(self.raw.body(&ast.inner))
    }
    #[inline(always)]
    pub fn set_body(self, ast: &mut Ast<'_, 'id>, body: Key<'id, SubRange<Stmt>>) {
        self.raw.set_body(&mut ast.inner, (body).raw);
    }
}
impl<'id> Key<'id, WhileStatement> {
    #[inline(always)]
    pub fn test(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.test(&ast.inner))
    }
    #[inline(always)]
    pub fn body(self, ast: &Ast<'_, 'id>) -> Key<'id, Stmt> {
        Key::new(self.raw.body(&ast.inner))
    }
    #[inline(always)]
    pub fn set_test(self, ast: &mut Ast<'_, 'id>, test: Key<'id, Expr>) {
        self.raw.set_test(&mut ast.inner, (test).raw);
    }
    #[inline(always)]
    pub fn set_body(self, ast: &mut Ast<'_, 'id>, body: Key<'id, Stmt>) {
        self.raw.set_body(&mut ast.inner, (body).raw);
    }
}
impl<'id> Key<'id, DoWhileStatement> {
    #[inline(always)]
    pub fn body(self, ast: &Ast<'_, 'id>) -> Key<'id, Stmt> {
        Key::new(self.raw.body(&ast.inner))
    }
    #[inline(always)]
    pub fn test(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.test(&ast.inner))
    }
    #[inline(always)]
    pub fn set_body(self, ast: &mut Ast<'_, 'id>, body: Key<'id, Stmt>) {
        self.raw.set_body(&mut ast.inner, (body).raw);
    }
    #[inline(always)]
    pub fn set_test(self, ast: &mut Ast<'_, 'id>, test: Key<'id, Expr>) {
        self.raw.set_test(&mut ast.inner, (test).raw);
    }
}
impl<'id> Key<'id, WithStatement> {
    #[inline(always)]
    pub fn object(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.object(&ast.inner))
    }
    #[inline(always)]
    pub fn body(self, ast: &Ast<'_, 'id>) -> Key<'id, Stmt> {
        Key::new(self.raw.body(&ast.inner))
    }
    #[inline(always)]
    pub fn set_object(self, ast: &mut Ast<'_, 'id>, object: Key<'id, Expr>) {
        self.raw.set_object(&mut ast.inner, (object).raw);
    }
    #[inline(always)]
    pub fn set_body(self, ast: &mut Ast<'_, 'id>, body: Key<'id, Stmt>) {
        self.raw.set_body(&mut ast.inner, (body).raw);
    }
}
impl<'id> Key<'id, FormalParameters> {
    #[inline(always)]
    pub fn items(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<FormalParameterItem>> {
        Key::new(self.raw.items(&ast.inner))
    }
    #[inline(always)]
    pub fn rest(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, FormalParameterRest>> {
        (self.raw.rest(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn kind(self, ast: &Ast<'_, 'id>) -> FormalParameterKind {
        self.raw.kind(&ast.inner)
    }
    #[inline(always)]
    pub fn set_items(self, ast: &mut Ast<'_, 'id>, items: Key<'id, SubRange<FormalParameterItem>>) {
        self.raw.set_items(&mut ast.inner, (items).raw);
    }
    #[inline(always)]
    pub fn set_rest(self, ast: &mut Ast<'_, 'id>, rest: Option<Key<'id, FormalParameterRest>>) {
        self.raw.set_rest(&mut ast.inner, (rest).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_kind(self, ast: &mut Ast<'_, 'id>, kind: FormalParameterKind) {
        self.raw.set_kind(&mut ast.inner, kind);
    }
}
impl<'id> Key<'id, FormalParameter> {
    #[inline(always)]
    pub fn decorators(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<Decorator>> {
        Key::new(self.raw.decorators(&ast.inner))
    }
    #[inline(always)]
    pub fn pattern(self, ast: &Ast<'_, 'id>) -> Key<'id, FormalParameterPattern> {
        Key::new(self.raw.pattern(&ast.inner))
    }
    #[inline(always)]
    pub fn type_annotation(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypeAnnotation>> {
        (self.raw.type_annotation(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn initializer(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Expr>> {
        (self.raw.initializer(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn optional(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.optional(&ast.inner)
    }
    #[inline(always)]
    pub fn set_decorators(self, ast: &mut Ast<'_, 'id>, decorators: Key<'id, SubRange<Decorator>>) {
        self.raw.set_decorators(&mut ast.inner, (decorators).raw);
    }
    #[inline(always)]
    pub fn set_pattern(self, ast: &mut Ast<'_, 'id>, pattern: Key<'id, FormalParameterPattern>) {
        self.raw.set_pattern(&mut ast.inner, (pattern).raw);
    }
    #[inline(always)]
    pub fn set_type_annotation(
        self,
        ast: &mut Ast<'_, 'id>,
        type_annotation: Option<Key<'id, TsTypeAnnotation>>,
    ) {
        self.raw
            .set_type_annotation(&mut ast.inner, (type_annotation).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_initializer(self, ast: &mut Ast<'_, 'id>, initializer: Option<Key<'id, Expr>>) {
        self.raw
            .set_initializer(&mut ast.inner, (initializer).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_optional(self, ast: &mut Ast<'_, 'id>, optional: bool) {
        self.raw.set_optional(&mut ast.inner, optional);
    }
}
impl<'id> Key<'id, FormalParameterRest> {
    #[inline(always)]
    pub fn decorators(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<Decorator>> {
        Key::new(self.raw.decorators(&ast.inner))
    }
    #[inline(always)]
    pub fn argument(self, ast: &Ast<'_, 'id>) -> Key<'id, FormalParameterPattern> {
        Key::new(self.raw.argument(&ast.inner))
    }
    #[inline(always)]
    pub fn type_annotation(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypeAnnotation>> {
        (self.raw.type_annotation(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn set_decorators(self, ast: &mut Ast<'_, 'id>, decorators: Key<'id, SubRange<Decorator>>) {
        self.raw.set_decorators(&mut ast.inner, (decorators).raw);
    }
    #[inline(always)]
    pub fn set_argument(self, ast: &mut Ast<'_, 'id>, argument: Key<'id, FormalParameterPattern>) {
        self.raw.set_argument(&mut ast.inner, (argument).raw);
    }
    #[inline(always)]
    pub fn set_type_annotation(
        self,
        ast: &mut Ast<'_, 'id>,
        type_annotation: Option<Key<'id, TsTypeAnnotation>>,
    ) {
        self.raw
            .set_type_annotation(&mut ast.inner, (type_annotation).map(Key::into_raw));
    }
}
impl<'id> Key<'id, ArrayExpression> {
    #[inline(always)]
    pub fn elements(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<Option<Argument>>> {
        Key::new(self.raw.elements(&ast.inner))
    }
    #[inline(always)]
    pub fn set_elements(
        self,
        ast: &mut Ast<'_, 'id>,
        elements: Key<'id, SubRange<Option<Argument>>>,
    ) {
        self.raw.set_elements(&mut ast.inner, (elements).raw);
    }
}
impl<'id> Key<'id, ObjectExpression> {
    #[inline(always)]
    pub fn properties(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<ObjectPropertyKind>> {
        Key::new(self.raw.properties(&ast.inner))
    }
    #[inline(always)]
    pub fn set_properties(
        self,
        ast: &mut Ast<'_, 'id>,
        properties: Key<'id, SubRange<ObjectPropertyKind>>,
    ) {
        self.raw.set_properties(&mut ast.inner, (properties).raw);
    }
}
impl<'id> Key<'id, SpreadElement> {
    #[inline(always)]
    pub fn argument(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.argument(&ast.inner))
    }
    #[inline(always)]
    pub fn set_argument(self, ast: &mut Ast<'_, 'id>, argument: Key<'id, Expr>) {
        self.raw.set_argument(&mut ast.inner, (argument).raw);
    }
}
impl<'id> Key<'id, ObjectProperty> {
    #[inline(always)]
    pub fn key(self, ast: &Ast<'_, 'id>) -> Key<'id, PropertyKey> {
        Key::new(self.raw.key(&ast.inner))
    }
    #[inline(always)]
    pub fn value(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.value(&ast.inner))
    }
    #[inline(always)]
    pub fn kind(self, ast: &Ast<'_, 'id>) -> PropertyKind {
        self.raw.kind(&ast.inner)
    }
    #[inline(always)]
    pub fn method(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.method(&ast.inner)
    }
    #[inline(always)]
    pub fn shorthand(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.shorthand(&ast.inner)
    }
    #[inline(always)]
    pub fn computed(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.computed(&ast.inner)
    }
    #[inline(always)]
    pub fn set_key(self, ast: &mut Ast<'_, 'id>, key: Key<'id, PropertyKey>) {
        self.raw.set_key(&mut ast.inner, (key).raw);
    }
    #[inline(always)]
    pub fn set_value(self, ast: &mut Ast<'_, 'id>, value: Key<'id, Expr>) {
        self.raw.set_value(&mut ast.inner, (value).raw);
    }
    #[inline(always)]
    pub fn set_kind(self, ast: &mut Ast<'_, 'id>, kind: PropertyKind) {
        self.raw.set_kind(&mut ast.inner, kind);
    }
    #[inline(always)]
    pub fn set_method(self, ast: &mut Ast<'_, 'id>, method: bool) {
        self.raw.set_method(&mut ast.inner, method);
    }
    #[inline(always)]
    pub fn set_shorthand(self, ast: &mut Ast<'_, 'id>, shorthand: bool) {
        self.raw.set_shorthand(&mut ast.inner, shorthand);
    }
    #[inline(always)]
    pub fn set_computed(self, ast: &mut Ast<'_, 'id>, computed: bool) {
        self.raw.set_computed(&mut ast.inner, computed);
    }
}
impl<'id> Key<'id, ParenthesizedExpression> {
    #[inline(always)]
    pub fn expression(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.expression(&ast.inner))
    }
    #[inline(always)]
    pub fn set_expression(self, ast: &mut Ast<'_, 'id>, expression: Key<'id, Expr>) {
        self.raw.set_expression(&mut ast.inner, (expression).raw);
    }
}
impl<'id> Key<'id, ArrowFunctionExpression> {
    #[inline(always)]
    pub fn expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.expression(&ast.inner)
    }
    #[inline(always)]
    pub fn r#async(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.r#async(&ast.inner)
    }
    #[inline(always)]
    pub fn type_parameters(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsTypeParameterDeclaration>> {
        (self.raw.type_parameters(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn params(self, ast: &Ast<'_, 'id>) -> Key<'id, FormalParameters> {
        Key::new(self.raw.params(&ast.inner))
    }
    #[inline(always)]
    pub fn return_type(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypeAnnotation>> {
        (self.raw.return_type(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn body(self, ast: &Ast<'_, 'id>) -> Key<'id, ArrowFunctionBody> {
        Key::new(self.raw.body(&ast.inner))
    }
    #[inline(always)]
    pub fn set_expression(self, ast: &mut Ast<'_, 'id>, expression: bool) {
        self.raw.set_expression(&mut ast.inner, expression);
    }
    #[inline(always)]
    pub fn set_async(self, ast: &mut Ast<'_, 'id>, r#async: bool) {
        self.raw.set_async(&mut ast.inner, r#async);
    }
    #[inline(always)]
    pub fn set_type_parameters(
        self,
        ast: &mut Ast<'_, 'id>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
    ) {
        self.raw
            .set_type_parameters(&mut ast.inner, (type_parameters).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_params(self, ast: &mut Ast<'_, 'id>, params: Key<'id, FormalParameters>) {
        self.raw.set_params(&mut ast.inner, (params).raw);
    }
    #[inline(always)]
    pub fn set_return_type(
        self,
        ast: &mut Ast<'_, 'id>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
    ) {
        self.raw
            .set_return_type(&mut ast.inner, (return_type).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_body(self, ast: &mut Ast<'_, 'id>, body: Key<'id, ArrowFunctionBody>) {
        self.raw.set_body(&mut ast.inner, (body).raw);
    }
}
impl<'id> Key<'id, SequenceExpression> {
    #[inline(always)]
    pub fn expressions(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<Expr>> {
        Key::new(self.raw.expressions(&ast.inner))
    }
    #[inline(always)]
    pub fn set_expressions(self, ast: &mut Ast<'_, 'id>, expressions: Key<'id, SubRange<Expr>>) {
        self.raw.set_expressions(&mut ast.inner, (expressions).raw);
    }
}
impl<'id> Key<'id, MemberExpression> {
    #[inline(always)]
    pub fn object(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.object(&ast.inner))
    }
    #[inline(always)]
    pub fn property(self, ast: &Ast<'_, 'id>) -> Key<'id, PropertyKey> {
        Key::new(self.raw.property(&ast.inner))
    }
    #[inline(always)]
    pub fn computed(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.computed(&ast.inner)
    }
    #[inline(always)]
    pub fn optional(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.optional(&ast.inner)
    }
    #[inline(always)]
    pub fn set_object(self, ast: &mut Ast<'_, 'id>, object: Key<'id, Expr>) {
        self.raw.set_object(&mut ast.inner, (object).raw);
    }
    #[inline(always)]
    pub fn set_property(self, ast: &mut Ast<'_, 'id>, property: Key<'id, PropertyKey>) {
        self.raw.set_property(&mut ast.inner, (property).raw);
    }
    #[inline(always)]
    pub fn set_computed(self, ast: &mut Ast<'_, 'id>, computed: bool) {
        self.raw.set_computed(&mut ast.inner, computed);
    }
    #[inline(always)]
    pub fn set_optional(self, ast: &mut Ast<'_, 'id>, optional: bool) {
        self.raw.set_optional(&mut ast.inner, optional);
    }
}
impl<'id> Key<'id, CallExpression> {
    #[inline(always)]
    pub fn callee(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.callee(&ast.inner))
    }
    #[inline(always)]
    pub fn type_arguments(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsTypeParameterInstantiation>> {
        (self.raw.type_arguments(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn arguments(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<Argument>> {
        Key::new(self.raw.arguments(&ast.inner))
    }
    #[inline(always)]
    pub fn optional(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.optional(&ast.inner)
    }
    #[inline(always)]
    pub fn pure(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.pure(&ast.inner)
    }
    #[inline(always)]
    pub fn set_callee(self, ast: &mut Ast<'_, 'id>, callee: Key<'id, Expr>) {
        self.raw.set_callee(&mut ast.inner, (callee).raw);
    }
    #[inline(always)]
    pub fn set_type_arguments(
        self,
        ast: &mut Ast<'_, 'id>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
    ) {
        self.raw
            .set_type_arguments(&mut ast.inner, (type_arguments).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_arguments(self, ast: &mut Ast<'_, 'id>, arguments: Key<'id, SubRange<Argument>>) {
        self.raw.set_arguments(&mut ast.inner, (arguments).raw);
    }
    #[inline(always)]
    pub fn set_optional(self, ast: &mut Ast<'_, 'id>, optional: bool) {
        self.raw.set_optional(&mut ast.inner, optional);
    }
    #[inline(always)]
    pub fn set_pure(self, ast: &mut Ast<'_, 'id>, pure: bool) {
        self.raw.set_pure(&mut ast.inner, pure);
    }
}
impl<'id> Key<'id, ChainExpression> {
    #[inline(always)]
    pub fn expression(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.expression(&ast.inner))
    }
    #[inline(always)]
    pub fn set_expression(self, ast: &mut Ast<'_, 'id>, expression: Key<'id, Expr>) {
        self.raw.set_expression(&mut ast.inner, (expression).raw);
    }
}
impl<'id> Key<'id, TaggedTemplateExpression> {
    #[inline(always)]
    pub fn tag(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.tag(&ast.inner))
    }
    #[inline(always)]
    pub fn type_arguments(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsTypeParameterInstantiation>> {
        (self.raw.type_arguments(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn quasi(self, ast: &Ast<'_, 'id>) -> Key<'id, TemplateLiteral> {
        Key::new(self.raw.quasi(&ast.inner))
    }
    #[inline(always)]
    pub fn set_tag(self, ast: &mut Ast<'_, 'id>, tag: Key<'id, Expr>) {
        self.raw.set_tag(&mut ast.inner, (tag).raw);
    }
    #[inline(always)]
    pub fn set_type_arguments(
        self,
        ast: &mut Ast<'_, 'id>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
    ) {
        self.raw
            .set_type_arguments(&mut ast.inner, (type_arguments).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_quasi(self, ast: &mut Ast<'_, 'id>, quasi: Key<'id, TemplateLiteral>) {
        self.raw.set_quasi(&mut ast.inner, (quasi).raw);
    }
}
impl<'id> Key<'id, NewExpression> {
    #[inline(always)]
    pub fn callee(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.callee(&ast.inner))
    }
    #[inline(always)]
    pub fn type_arguments(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsTypeParameterInstantiation>> {
        (self.raw.type_arguments(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn arguments(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<Argument>> {
        Key::new(self.raw.arguments(&ast.inner))
    }
    #[inline(always)]
    pub fn set_callee(self, ast: &mut Ast<'_, 'id>, callee: Key<'id, Expr>) {
        self.raw.set_callee(&mut ast.inner, (callee).raw);
    }
    #[inline(always)]
    pub fn set_type_arguments(
        self,
        ast: &mut Ast<'_, 'id>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
    ) {
        self.raw
            .set_type_arguments(&mut ast.inner, (type_arguments).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_arguments(self, ast: &mut Ast<'_, 'id>, arguments: Key<'id, SubRange<Argument>>) {
        self.raw.set_arguments(&mut ast.inner, (arguments).raw);
    }
}
impl<'id> Key<'id, AwaitExpression> {
    #[inline(always)]
    pub fn argument(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.argument(&ast.inner))
    }
    #[inline(always)]
    pub fn set_argument(self, ast: &mut Ast<'_, 'id>, argument: Key<'id, Expr>) {
        self.raw.set_argument(&mut ast.inner, (argument).raw);
    }
}
impl<'id> Key<'id, YieldExpression> {
    #[inline(always)]
    pub fn argument(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Expr>> {
        (self.raw.argument(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn delegate(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.delegate(&ast.inner)
    }
    #[inline(always)]
    pub fn set_argument(self, ast: &mut Ast<'_, 'id>, argument: Option<Key<'id, Expr>>) {
        self.raw
            .set_argument(&mut ast.inner, (argument).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_delegate(self, ast: &mut Ast<'_, 'id>, delegate: bool) {
        self.raw.set_delegate(&mut ast.inner, delegate);
    }
}
impl<'id> Key<'id, MetaProperty> {
    #[inline(always)]
    pub fn meta(self, ast: &Ast<'_, 'id>) -> Key<'id, IdentifierName> {
        Key::new(self.raw.meta(&ast.inner))
    }
    #[inline(always)]
    pub fn property(self, ast: &Ast<'_, 'id>) -> Key<'id, IdentifierName> {
        Key::new(self.raw.property(&ast.inner))
    }
    #[inline(always)]
    pub fn set_meta(self, ast: &mut Ast<'_, 'id>, meta: Key<'id, IdentifierName>) {
        self.raw.set_meta(&mut ast.inner, (meta).raw);
    }
    #[inline(always)]
    pub fn set_property(self, ast: &mut Ast<'_, 'id>, property: Key<'id, IdentifierName>) {
        self.raw.set_property(&mut ast.inner, (property).raw);
    }
}
impl<'id> Key<'id, ImportExpression> {
    #[inline(always)]
    pub fn source(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.source(&ast.inner))
    }
    #[inline(always)]
    pub fn options(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Expr>> {
        (self.raw.options(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn phase(self, ast: &Ast<'_, 'id>) -> Option<ImportPhase> {
        self.raw.phase(&ast.inner)
    }
    #[inline(always)]
    pub fn sync(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.sync(&ast.inner)
    }
    #[inline(always)]
    pub fn set_source(self, ast: &mut Ast<'_, 'id>, source: Key<'id, Expr>) {
        self.raw.set_source(&mut ast.inner, (source).raw);
    }
    #[inline(always)]
    pub fn set_options(self, ast: &mut Ast<'_, 'id>, options: Option<Key<'id, Expr>>) {
        self.raw
            .set_options(&mut ast.inner, (options).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_phase(self, ast: &mut Ast<'_, 'id>, phase: Option<ImportPhase>) {
        self.raw.set_phase(&mut ast.inner, phase);
    }
    #[inline(always)]
    pub fn set_sync(self, ast: &mut Ast<'_, 'id>, sync: bool) {
        self.raw.set_sync(&mut ast.inner, sync);
    }
}
impl<'id> Key<'id, ImportDeclaration> {
    #[inline(always)]
    pub fn specifiers(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<ImportDeclarationSpecifier>> {
        Key::new(self.raw.specifiers(&ast.inner))
    }
    #[inline(always)]
    pub fn source(self, ast: &Ast<'_, 'id>) -> Key<'id, StringLiteral> {
        Key::new(self.raw.source(&ast.inner))
    }
    #[inline(always)]
    pub fn attributes(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<ImportAttribute>> {
        Key::new(self.raw.attributes(&ast.inner))
    }
    #[inline(always)]
    pub fn phase(self, ast: &Ast<'_, 'id>) -> Option<ImportPhase> {
        self.raw.phase(&ast.inner)
    }
    #[inline(always)]
    pub fn import_kind(self, ast: &Ast<'_, 'id>) -> ImportOrExportKind {
        self.raw.import_kind(&ast.inner)
    }
    #[inline(always)]
    pub fn set_specifiers(
        self,
        ast: &mut Ast<'_, 'id>,
        specifiers: Key<'id, SubRange<ImportDeclarationSpecifier>>,
    ) {
        self.raw.set_specifiers(&mut ast.inner, (specifiers).raw);
    }
    #[inline(always)]
    pub fn set_source(self, ast: &mut Ast<'_, 'id>, source: Key<'id, StringLiteral>) {
        self.raw.set_source(&mut ast.inner, (source).raw);
    }
    #[inline(always)]
    pub fn set_attributes(
        self,
        ast: &mut Ast<'_, 'id>,
        attributes: Key<'id, SubRange<ImportAttribute>>,
    ) {
        self.raw.set_attributes(&mut ast.inner, (attributes).raw);
    }
    #[inline(always)]
    pub fn set_phase(self, ast: &mut Ast<'_, 'id>, phase: Option<ImportPhase>) {
        self.raw.set_phase(&mut ast.inner, phase);
    }
    #[inline(always)]
    pub fn set_import_kind(self, ast: &mut Ast<'_, 'id>, import_kind: ImportOrExportKind) {
        self.raw.set_import_kind(&mut ast.inner, import_kind);
    }
}
impl<'id> Key<'id, ImportSpecifier> {
    #[inline(always)]
    pub fn imported(self, ast: &Ast<'_, 'id>) -> Key<'id, ModuleExportName> {
        Key::new(self.raw.imported(&ast.inner))
    }
    #[inline(always)]
    pub fn local(self, ast: &Ast<'_, 'id>) -> Key<'id, BindingIdentifier> {
        Key::new(self.raw.local(&ast.inner))
    }
    #[inline(always)]
    pub fn import_kind(self, ast: &Ast<'_, 'id>) -> ImportOrExportKind {
        self.raw.import_kind(&ast.inner)
    }
    #[inline(always)]
    pub fn set_imported(self, ast: &mut Ast<'_, 'id>, imported: Key<'id, ModuleExportName>) {
        self.raw.set_imported(&mut ast.inner, (imported).raw);
    }
    #[inline(always)]
    pub fn set_local(self, ast: &mut Ast<'_, 'id>, local: Key<'id, BindingIdentifier>) {
        self.raw.set_local(&mut ast.inner, (local).raw);
    }
    #[inline(always)]
    pub fn set_import_kind(self, ast: &mut Ast<'_, 'id>, import_kind: ImportOrExportKind) {
        self.raw.set_import_kind(&mut ast.inner, import_kind);
    }
}
impl<'id> Key<'id, ImportDefaultSpecifier> {
    #[inline(always)]
    pub fn local(self, ast: &Ast<'_, 'id>) -> Key<'id, BindingIdentifier> {
        Key::new(self.raw.local(&ast.inner))
    }
    #[inline(always)]
    pub fn set_local(self, ast: &mut Ast<'_, 'id>, local: Key<'id, BindingIdentifier>) {
        self.raw.set_local(&mut ast.inner, (local).raw);
    }
}
impl<'id> Key<'id, ImportNamespaceSpecifier> {
    #[inline(always)]
    pub fn local(self, ast: &Ast<'_, 'id>) -> Key<'id, BindingIdentifier> {
        Key::new(self.raw.local(&ast.inner))
    }
    #[inline(always)]
    pub fn set_local(self, ast: &mut Ast<'_, 'id>, local: Key<'id, BindingIdentifier>) {
        self.raw.set_local(&mut ast.inner, (local).raw);
    }
}
impl<'id> Key<'id, ImportAttribute> {
    #[inline(always)]
    pub fn key(self, ast: &Ast<'_, 'id>) -> Key<'id, ModuleExportName> {
        Key::new(self.raw.key(&ast.inner))
    }
    #[inline(always)]
    pub fn value(self, ast: &Ast<'_, 'id>) -> Key<'id, StringLiteral> {
        Key::new(self.raw.value(&ast.inner))
    }
    #[inline(always)]
    pub fn set_key(self, ast: &mut Ast<'_, 'id>, key: Key<'id, ModuleExportName>) {
        self.raw.set_key(&mut ast.inner, (key).raw);
    }
    #[inline(always)]
    pub fn set_value(self, ast: &mut Ast<'_, 'id>, value: Key<'id, StringLiteral>) {
        self.raw.set_value(&mut ast.inner, (value).raw);
    }
}
impl<'id> Key<'id, ExportNamedDeclaration> {
    #[inline(always)]
    pub fn declaration(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Decl>> {
        (self.raw.declaration(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn specifiers(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<ExportSpecifier>> {
        Key::new(self.raw.specifiers(&ast.inner))
    }
    #[inline(always)]
    pub fn source(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, StringLiteral>> {
        (self.raw.source(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn attributes(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<ImportAttribute>> {
        Key::new(self.raw.attributes(&ast.inner))
    }
    #[inline(always)]
    pub fn export_kind(self, ast: &Ast<'_, 'id>) -> ImportOrExportKind {
        self.raw.export_kind(&ast.inner)
    }
    #[inline(always)]
    pub fn set_declaration(self, ast: &mut Ast<'_, 'id>, declaration: Option<Key<'id, Decl>>) {
        self.raw
            .set_declaration(&mut ast.inner, (declaration).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_specifiers(
        self,
        ast: &mut Ast<'_, 'id>,
        specifiers: Key<'id, SubRange<ExportSpecifier>>,
    ) {
        self.raw.set_specifiers(&mut ast.inner, (specifiers).raw);
    }
    #[inline(always)]
    pub fn set_source(self, ast: &mut Ast<'_, 'id>, source: Option<Key<'id, StringLiteral>>) {
        self.raw
            .set_source(&mut ast.inner, (source).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_attributes(
        self,
        ast: &mut Ast<'_, 'id>,
        attributes: Key<'id, SubRange<ImportAttribute>>,
    ) {
        self.raw.set_attributes(&mut ast.inner, (attributes).raw);
    }
    #[inline(always)]
    pub fn set_export_kind(self, ast: &mut Ast<'_, 'id>, export_kind: ImportOrExportKind) {
        self.raw.set_export_kind(&mut ast.inner, export_kind);
    }
}
impl<'id> Key<'id, ExportDefaultDeclaration> {
    #[inline(always)]
    pub fn declaration(self, ast: &Ast<'_, 'id>) -> Key<'id, ExportDefaultDeclarationKind> {
        Key::new(self.raw.declaration(&ast.inner))
    }
    #[inline(always)]
    pub fn set_declaration(
        self,
        ast: &mut Ast<'_, 'id>,
        declaration: Key<'id, ExportDefaultDeclarationKind>,
    ) {
        self.raw.set_declaration(&mut ast.inner, (declaration).raw);
    }
}
impl<'id> Key<'id, ExportAllDeclaration> {
    #[inline(always)]
    pub fn exported(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, ModuleExportName>> {
        (self.raw.exported(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn source(self, ast: &Ast<'_, 'id>) -> Key<'id, StringLiteral> {
        Key::new(self.raw.source(&ast.inner))
    }
    #[inline(always)]
    pub fn attributes(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<ImportAttribute>> {
        Key::new(self.raw.attributes(&ast.inner))
    }
    #[inline(always)]
    pub fn export_kind(self, ast: &Ast<'_, 'id>) -> ImportOrExportKind {
        self.raw.export_kind(&ast.inner)
    }
    #[inline(always)]
    pub fn set_exported(
        self,
        ast: &mut Ast<'_, 'id>,
        exported: Option<Key<'id, ModuleExportName>>,
    ) {
        self.raw
            .set_exported(&mut ast.inner, (exported).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_source(self, ast: &mut Ast<'_, 'id>, source: Key<'id, StringLiteral>) {
        self.raw.set_source(&mut ast.inner, (source).raw);
    }
    #[inline(always)]
    pub fn set_attributes(
        self,
        ast: &mut Ast<'_, 'id>,
        attributes: Key<'id, SubRange<ImportAttribute>>,
    ) {
        self.raw.set_attributes(&mut ast.inner, (attributes).raw);
    }
    #[inline(always)]
    pub fn set_export_kind(self, ast: &mut Ast<'_, 'id>, export_kind: ImportOrExportKind) {
        self.raw.set_export_kind(&mut ast.inner, export_kind);
    }
}
impl<'id> Key<'id, ExportSpecifier> {
    #[inline(always)]
    pub fn local(self, ast: &Ast<'_, 'id>) -> Key<'id, ModuleExportName> {
        Key::new(self.raw.local(&ast.inner))
    }
    #[inline(always)]
    pub fn exported(self, ast: &Ast<'_, 'id>) -> Key<'id, ModuleExportName> {
        Key::new(self.raw.exported(&ast.inner))
    }
    #[inline(always)]
    pub fn export_kind(self, ast: &Ast<'_, 'id>) -> ImportOrExportKind {
        self.raw.export_kind(&ast.inner)
    }
    #[inline(always)]
    pub fn set_local(self, ast: &mut Ast<'_, 'id>, local: Key<'id, ModuleExportName>) {
        self.raw.set_local(&mut ast.inner, (local).raw);
    }
    #[inline(always)]
    pub fn set_exported(self, ast: &mut Ast<'_, 'id>, exported: Key<'id, ModuleExportName>) {
        self.raw.set_exported(&mut ast.inner, (exported).raw);
    }
    #[inline(always)]
    pub fn set_export_kind(self, ast: &mut Ast<'_, 'id>, export_kind: ImportOrExportKind) {
        self.raw.set_export_kind(&mut ast.inner, export_kind);
    }
}
impl<'id> Key<'id, Hashbang> {
    #[inline(always)]
    pub fn value(self, ast: &Ast<'_, 'id>) -> Key<'id, AstUtf8> {
        Key::new(self.raw.value(&ast.inner))
    }
    #[inline(always)]
    pub fn set_value(self, ast: &mut Ast<'_, 'id>, value: Key<'id, AstUtf8>) {
        self.raw.set_value(&mut ast.inner, (value).raw);
    }
}
impl<'id> Key<'id, TsType> {
    #[inline(always)]
    pub fn is_ts_any_keyword(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_any_keyword(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_unknown_keyword(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_unknown_keyword(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_never_keyword(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_never_keyword(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_void_keyword(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_void_keyword(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_null_keyword(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_null_keyword(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_undefined_keyword(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_undefined_keyword(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_string_keyword(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_string_keyword(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_number_keyword(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_number_keyword(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_big_int_keyword(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_big_int_keyword(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_boolean_keyword(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_boolean_keyword(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_symbol_keyword(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_symbol_keyword(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_object_keyword(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_object_keyword(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_intrinsic_keyword(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_intrinsic_keyword(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_this_type(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_this_type(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_type_reference(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_type_reference(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_type_query(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_type_query(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_import_type(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_import_type(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_literal_type(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_literal_type(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_template_literal_type(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_template_literal_type(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_array_type(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_array_type(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_indexed_access_type(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_indexed_access_type(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_tuple_type(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_tuple_type(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_optional_type(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_optional_type(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_rest_type(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_rest_type(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_js_doc_nullable_type(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_js_doc_nullable_type(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_js_doc_non_nullable_type(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_js_doc_non_nullable_type(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_js_doc_unknown_type(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_js_doc_unknown_type(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_union_type(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_union_type(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_intersection_type(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_intersection_type(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_conditional_type(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_conditional_type(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_infer_type(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_infer_type(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_type_operator(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_type_operator(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_parenthesized_type(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_parenthesized_type(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_function_type(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_function_type(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_constructor_type(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_constructor_type(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_type_predicate(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_type_predicate(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_type_literal(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_type_literal(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_mapped_type(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_mapped_type(&ast.inner)
    }
    #[inline(always)]
    pub fn as_ts_any_keyword(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsAnyKeyword>> {
        self.raw.as_ts_any_keyword(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_unknown_keyword(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsUnknownKeyword>> {
        self.raw.as_ts_unknown_keyword(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_never_keyword(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsNeverKeyword>> {
        self.raw.as_ts_never_keyword(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_void_keyword(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsVoidKeyword>> {
        self.raw.as_ts_void_keyword(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_null_keyword(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsNullKeyword>> {
        self.raw.as_ts_null_keyword(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_undefined_keyword(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsUndefinedKeyword>> {
        self.raw.as_ts_undefined_keyword(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_string_keyword(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsStringKeyword>> {
        self.raw.as_ts_string_keyword(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_number_keyword(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsNumberKeyword>> {
        self.raw.as_ts_number_keyword(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_big_int_keyword(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsBigIntKeyword>> {
        self.raw.as_ts_big_int_keyword(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_boolean_keyword(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsBooleanKeyword>> {
        self.raw.as_ts_boolean_keyword(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_symbol_keyword(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsSymbolKeyword>> {
        self.raw.as_ts_symbol_keyword(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_object_keyword(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsObjectKeyword>> {
        self.raw.as_ts_object_keyword(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_intrinsic_keyword(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsIntrinsicKeyword>> {
        self.raw.as_ts_intrinsic_keyword(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_this_type(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsThisType>> {
        self.raw.as_ts_this_type(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_type_reference(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypeReference>> {
        self.raw.as_ts_type_reference(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_type_query(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypeQuery>> {
        self.raw.as_ts_type_query(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_import_type(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsImportType>> {
        self.raw.as_ts_import_type(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_literal_type(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsLiteralType>> {
        self.raw.as_ts_literal_type(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_template_literal_type(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsTemplateLiteralType>> {
        self.raw
            .as_ts_template_literal_type(&ast.inner)
            .map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_array_type(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsArrayType>> {
        self.raw.as_ts_array_type(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_indexed_access_type(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsIndexedAccessType>> {
        self.raw.as_ts_indexed_access_type(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_tuple_type(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTupleType>> {
        self.raw.as_ts_tuple_type(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_optional_type(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsOptionalType>> {
        self.raw.as_ts_optional_type(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_rest_type(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsRestType>> {
        self.raw.as_ts_rest_type(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_js_doc_nullable_type(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsJsDocNullableType>> {
        self.raw
            .as_ts_js_doc_nullable_type(&ast.inner)
            .map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_js_doc_non_nullable_type(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsJsDocNonNullableType>> {
        self.raw
            .as_ts_js_doc_non_nullable_type(&ast.inner)
            .map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_js_doc_unknown_type(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsJsDocUnknownType>> {
        self.raw.as_ts_js_doc_unknown_type(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_union_type(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsUnionType>> {
        self.raw.as_ts_union_type(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_intersection_type(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsIntersectionType>> {
        self.raw.as_ts_intersection_type(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_conditional_type(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsConditionalType>> {
        self.raw.as_ts_conditional_type(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_infer_type(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsInferType>> {
        self.raw.as_ts_infer_type(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_type_operator(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypeOperator>> {
        self.raw.as_ts_type_operator(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_parenthesized_type(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsParenthesizedType>> {
        self.raw.as_ts_parenthesized_type(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_function_type(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsFunctionType>> {
        self.raw.as_ts_function_type(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_constructor_type(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsConstructorType>> {
        self.raw.as_ts_constructor_type(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_type_predicate(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypePredicate>> {
        self.raw.as_ts_type_predicate(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_type_literal(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypeLiteral>> {
        self.raw.as_ts_type_literal(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_mapped_type(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsMappedType>> {
        self.raw.as_ts_mapped_type(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, TsTypeName> {
    #[inline(always)]
    pub fn is_identifier_reference(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_identifier_reference(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_qualified_name(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_qualified_name(&ast.inner)
    }
    #[inline(always)]
    pub fn as_identifier_reference(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, IdentifierReference>> {
        self.raw.as_identifier_reference(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_qualified_name(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsQualifiedName>> {
        self.raw.as_ts_qualified_name(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, TsQualifiedNameLeft> {
    #[inline(always)]
    pub fn is_identifier_reference(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_identifier_reference(&ast.inner)
    }
    #[inline(always)]
    pub fn is_identifier_name(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_identifier_name(&ast.inner)
    }
    #[inline(always)]
    pub fn is_binding_identifier(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_binding_identifier(&ast.inner)
    }
    #[inline(always)]
    pub fn is_this_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_this_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_qualified_name(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_qualified_name(&ast.inner)
    }
    #[inline(always)]
    pub fn as_identifier_reference(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, IdentifierReference>> {
        self.raw.as_identifier_reference(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_identifier_name(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, IdentifierName>> {
        self.raw.as_identifier_name(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_binding_identifier(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, BindingIdentifier>> {
        self.raw.as_binding_identifier(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_this_expression(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, ThisExpression>> {
        self.raw.as_this_expression(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_qualified_name(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsQualifiedName>> {
        self.raw.as_ts_qualified_name(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, TsImportTypeQualifier> {
    #[inline(always)]
    pub fn is_identifier_name(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_identifier_name(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_qualified_name(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_qualified_name(&ast.inner)
    }
    #[inline(always)]
    pub fn as_identifier_name(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, IdentifierName>> {
        self.raw.as_identifier_name(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_qualified_name(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsQualifiedName>> {
        self.raw.as_ts_qualified_name(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, TsTypeQueryExprName> {
    #[inline(always)]
    pub fn is_ts_type_name(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_type_name(&ast.inner)
    }
    #[inline(always)]
    pub fn is_this_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_this_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_import_type(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_import_type(&ast.inner)
    }
    #[inline(always)]
    pub fn as_ts_type_name(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypeName>> {
        self.raw.as_ts_type_name(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_this_expression(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, ThisExpression>> {
        self.raw.as_this_expression(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_import_type(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsImportType>> {
        self.raw.as_ts_import_type(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, TsLiteral> {
    #[inline(always)]
    pub fn is_string_literal(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_string_literal(&ast.inner)
    }
    #[inline(always)]
    pub fn is_numeric_literal(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_numeric_literal(&ast.inner)
    }
    #[inline(always)]
    pub fn is_big_int_literal(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_big_int_literal(&ast.inner)
    }
    #[inline(always)]
    pub fn is_boolean_literal(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_boolean_literal(&ast.inner)
    }
    #[inline(always)]
    pub fn is_template_literal(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_template_literal(&ast.inner)
    }
    #[inline(always)]
    pub fn is_unary_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_unary_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn as_string_literal(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, StringLiteral>> {
        self.raw.as_string_literal(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_numeric_literal(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, NumericLiteral>> {
        self.raw.as_numeric_literal(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_big_int_literal(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, BigIntLiteral>> {
        self.raw.as_big_int_literal(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_boolean_literal(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, BooleanLiteral>> {
        self.raw.as_boolean_literal(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_template_literal(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TemplateLiteral>> {
        self.raw.as_template_literal(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_unary_expression(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, UnaryExpression>> {
        self.raw.as_unary_expression(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, TsTupleElement> {
    #[inline(always)]
    pub fn is_ts_type(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_type(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_named_tuple_member(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_named_tuple_member(&ast.inner)
    }
    #[inline(always)]
    pub fn as_ts_type(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsType>> {
        self.raw.as_ts_type(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_named_tuple_member(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsNamedTupleMember>> {
        self.raw.as_ts_named_tuple_member(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, TsTypeElement> {
    #[inline(always)]
    pub fn is_ts_property_signature(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_property_signature(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_method_signature(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_method_signature(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_call_signature_declaration(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_call_signature_declaration(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_construct_signature_declaration(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_construct_signature_declaration(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_index_signature(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_index_signature(&ast.inner)
    }
    #[inline(always)]
    pub fn as_ts_property_signature(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsPropertySignature>> {
        self.raw.as_ts_property_signature(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_method_signature(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsMethodSignature>> {
        self.raw.as_ts_method_signature(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_call_signature_declaration(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsCallSignatureDeclaration>> {
        self.raw
            .as_ts_call_signature_declaration(&ast.inner)
            .map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_construct_signature_declaration(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsConstructSignatureDeclaration>> {
        self.raw
            .as_ts_construct_signature_declaration(&ast.inner)
            .map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_index_signature(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsIndexSignature>> {
        self.raw.as_ts_index_signature(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, TsTypePredicateName> {
    #[inline(always)]
    pub fn is_identifier_name(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_identifier_name(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_this_type(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_this_type(&ast.inner)
    }
    #[inline(always)]
    pub fn as_identifier_name(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, IdentifierName>> {
        self.raw.as_identifier_name(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_this_type(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsThisType>> {
        self.raw.as_ts_this_type(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, TsEnumMemberName> {
    #[inline(always)]
    pub fn is_identifier_name(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_identifier_name(&ast.inner)
    }
    #[inline(always)]
    pub fn is_string_literal(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_string_literal(&ast.inner)
    }
    #[inline(always)]
    pub fn is_template_literal(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_template_literal(&ast.inner)
    }
    #[inline(always)]
    pub fn as_identifier_name(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, IdentifierName>> {
        self.raw.as_identifier_name(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_string_literal(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, StringLiteral>> {
        self.raw.as_string_literal(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_template_literal(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TemplateLiteral>> {
        self.raw.as_template_literal(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, TsModuleName> {
    #[inline(always)]
    pub fn is_binding_identifier(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_binding_identifier(&ast.inner)
    }
    #[inline(always)]
    pub fn is_string_literal(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_string_literal(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_qualified_name(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_qualified_name(&ast.inner)
    }
    #[inline(always)]
    pub fn as_binding_identifier(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, BindingIdentifier>> {
        self.raw.as_binding_identifier(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_string_literal(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, StringLiteral>> {
        self.raw.as_string_literal(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_qualified_name(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsQualifiedName>> {
        self.raw.as_ts_qualified_name(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, TsModuleBody> {
    #[inline(always)]
    pub fn is_ts_module_block(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_module_block(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_module_declaration(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_module_declaration(&ast.inner)
    }
    #[inline(always)]
    pub fn as_ts_module_block(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsModuleBlock>> {
        self.raw.as_ts_module_block(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_module_declaration(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsModuleDeclaration>> {
        self.raw.as_ts_module_declaration(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, TsModuleReference> {
    #[inline(always)]
    pub fn is_ts_type_name(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_type_name(&ast.inner)
    }
    #[inline(always)]
    pub fn is_ts_external_module_reference(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_ts_external_module_reference(&ast.inner)
    }
    #[inline(always)]
    pub fn as_ts_type_name(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypeName>> {
        self.raw.as_ts_type_name(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_ts_external_module_reference(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsExternalModuleReference>> {
        self.raw
            .as_ts_external_module_reference(&ast.inner)
            .map(Key::new)
    }
}
impl<'id> Key<'id, TsFunction> {
    #[inline(always)]
    pub fn id(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, BindingIdentifier>> {
        (self.raw.id(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn type_parameters(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsTypeParameterDeclaration>> {
        (self.raw.type_parameters(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn this_param(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsThisParameter>> {
        (self.raw.this_param(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn params(self, ast: &Ast<'_, 'id>) -> Key<'id, FormalParameters> {
        Key::new(self.raw.params(&ast.inner))
    }
    #[inline(always)]
    pub fn return_type(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypeAnnotation>> {
        (self.raw.return_type(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn generator(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.generator(&ast.inner)
    }
    #[inline(always)]
    pub fn r#async(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.r#async(&ast.inner)
    }
    #[inline(always)]
    pub fn declare(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.declare(&ast.inner)
    }
    #[inline(always)]
    pub fn set_id(self, ast: &mut Ast<'_, 'id>, id: Option<Key<'id, BindingIdentifier>>) {
        self.raw.set_id(&mut ast.inner, (id).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_type_parameters(
        self,
        ast: &mut Ast<'_, 'id>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
    ) {
        self.raw
            .set_type_parameters(&mut ast.inner, (type_parameters).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_this_param(
        self,
        ast: &mut Ast<'_, 'id>,
        this_param: Option<Key<'id, TsThisParameter>>,
    ) {
        self.raw
            .set_this_param(&mut ast.inner, (this_param).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_params(self, ast: &mut Ast<'_, 'id>, params: Key<'id, FormalParameters>) {
        self.raw.set_params(&mut ast.inner, (params).raw);
    }
    #[inline(always)]
    pub fn set_return_type(
        self,
        ast: &mut Ast<'_, 'id>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
    ) {
        self.raw
            .set_return_type(&mut ast.inner, (return_type).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_generator(self, ast: &mut Ast<'_, 'id>, generator: bool) {
        self.raw.set_generator(&mut ast.inner, generator);
    }
    #[inline(always)]
    pub fn set_async(self, ast: &mut Ast<'_, 'id>, r#async: bool) {
        self.raw.set_async(&mut ast.inner, r#async);
    }
    #[inline(always)]
    pub fn set_declare(self, ast: &mut Ast<'_, 'id>, declare: bool) {
        self.raw.set_declare(&mut ast.inner, declare);
    }
}
impl<'id> Key<'id, TsMethodDefinition> {
    #[inline(always)]
    pub fn decorators(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<Decorator>> {
        Key::new(self.raw.decorators(&ast.inner))
    }
    #[inline(always)]
    pub fn key(self, ast: &Ast<'_, 'id>) -> Key<'id, PropertyKey> {
        Key::new(self.raw.key(&ast.inner))
    }
    #[inline(always)]
    pub fn value(self, ast: &Ast<'_, 'id>) -> Key<'id, TsFunction> {
        Key::new(self.raw.value(&ast.inner))
    }
    #[inline(always)]
    pub fn kind(self, ast: &Ast<'_, 'id>) -> MethodDefinitionKind {
        self.raw.kind(&ast.inner)
    }
    #[inline(always)]
    pub fn computed(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.computed(&ast.inner)
    }
    #[inline(always)]
    pub fn r#static(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.r#static(&ast.inner)
    }
    #[inline(always)]
    pub fn r#override(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.r#override(&ast.inner)
    }
    #[inline(always)]
    pub fn optional(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.optional(&ast.inner)
    }
    #[inline(always)]
    pub fn r#abstract(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.r#abstract(&ast.inner)
    }
    #[inline(always)]
    pub fn accessibility(self, ast: &Ast<'_, 'id>) -> Accessibility {
        self.raw.accessibility(&ast.inner)
    }
    #[inline(always)]
    pub fn set_decorators(self, ast: &mut Ast<'_, 'id>, decorators: Key<'id, SubRange<Decorator>>) {
        self.raw.set_decorators(&mut ast.inner, (decorators).raw);
    }
    #[inline(always)]
    pub fn set_key(self, ast: &mut Ast<'_, 'id>, key: Key<'id, PropertyKey>) {
        self.raw.set_key(&mut ast.inner, (key).raw);
    }
    #[inline(always)]
    pub fn set_value(self, ast: &mut Ast<'_, 'id>, value: Key<'id, TsFunction>) {
        self.raw.set_value(&mut ast.inner, (value).raw);
    }
    #[inline(always)]
    pub fn set_kind(self, ast: &mut Ast<'_, 'id>, kind: MethodDefinitionKind) {
        self.raw.set_kind(&mut ast.inner, kind);
    }
    #[inline(always)]
    pub fn set_computed(self, ast: &mut Ast<'_, 'id>, computed: bool) {
        self.raw.set_computed(&mut ast.inner, computed);
    }
    #[inline(always)]
    pub fn set_static(self, ast: &mut Ast<'_, 'id>, r#static: bool) {
        self.raw.set_static(&mut ast.inner, r#static);
    }
    #[inline(always)]
    pub fn set_override(self, ast: &mut Ast<'_, 'id>, r#override: bool) {
        self.raw.set_override(&mut ast.inner, r#override);
    }
    #[inline(always)]
    pub fn set_optional(self, ast: &mut Ast<'_, 'id>, optional: bool) {
        self.raw.set_optional(&mut ast.inner, optional);
    }
    #[inline(always)]
    pub fn set_abstract(self, ast: &mut Ast<'_, 'id>, r#abstract: bool) {
        self.raw.set_abstract(&mut ast.inner, r#abstract);
    }
    #[inline(always)]
    pub fn set_accessibility(self, ast: &mut Ast<'_, 'id>, accessibility: Accessibility) {
        self.raw.set_accessibility(&mut ast.inner, accessibility);
    }
}
impl<'id> Key<'id, TsTypeAnnotation> {
    #[inline(always)]
    pub fn type_annotation(self, ast: &Ast<'_, 'id>) -> Key<'id, TsType> {
        Key::new(self.raw.type_annotation(&ast.inner))
    }
    #[inline(always)]
    pub fn set_type_annotation(self, ast: &mut Ast<'_, 'id>, type_annotation: Key<'id, TsType>) {
        self.raw
            .set_type_annotation(&mut ast.inner, (type_annotation).raw);
    }
}
impl<'id> Key<'id, TsAnyKeyword> {}
impl<'id> Key<'id, TsUnknownKeyword> {}
impl<'id> Key<'id, TsNeverKeyword> {}
impl<'id> Key<'id, TsVoidKeyword> {}
impl<'id> Key<'id, TsNullKeyword> {}
impl<'id> Key<'id, TsUndefinedKeyword> {}
impl<'id> Key<'id, TsStringKeyword> {}
impl<'id> Key<'id, TsNumberKeyword> {}
impl<'id> Key<'id, TsBigIntKeyword> {}
impl<'id> Key<'id, TsBooleanKeyword> {}
impl<'id> Key<'id, TsSymbolKeyword> {}
impl<'id> Key<'id, TsObjectKeyword> {}
impl<'id> Key<'id, TsIntrinsicKeyword> {}
impl<'id> Key<'id, TsThisType> {}
impl<'id> Key<'id, TsTypeReference> {
    #[inline(always)]
    pub fn type_name(self, ast: &Ast<'_, 'id>) -> Key<'id, TsTypeName> {
        Key::new(self.raw.type_name(&ast.inner))
    }
    #[inline(always)]
    pub fn type_arguments(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsTypeParameterInstantiation>> {
        (self.raw.type_arguments(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn set_type_name(self, ast: &mut Ast<'_, 'id>, type_name: Key<'id, TsTypeName>) {
        self.raw.set_type_name(&mut ast.inner, (type_name).raw);
    }
    #[inline(always)]
    pub fn set_type_arguments(
        self,
        ast: &mut Ast<'_, 'id>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
    ) {
        self.raw
            .set_type_arguments(&mut ast.inner, (type_arguments).map(Key::into_raw));
    }
}
impl<'id> Key<'id, TsQualifiedName> {
    #[inline(always)]
    pub fn left(self, ast: &Ast<'_, 'id>) -> Key<'id, TsQualifiedNameLeft> {
        Key::new(self.raw.left(&ast.inner))
    }
    #[inline(always)]
    pub fn right(self, ast: &Ast<'_, 'id>) -> Key<'id, IdentifierName> {
        Key::new(self.raw.right(&ast.inner))
    }
    #[inline(always)]
    pub fn set_left(self, ast: &mut Ast<'_, 'id>, left: Key<'id, TsQualifiedNameLeft>) {
        self.raw.set_left(&mut ast.inner, (left).raw);
    }
    #[inline(always)]
    pub fn set_right(self, ast: &mut Ast<'_, 'id>, right: Key<'id, IdentifierName>) {
        self.raw.set_right(&mut ast.inner, (right).raw);
    }
}
impl<'id> Key<'id, TsTypeQuery> {
    #[inline(always)]
    pub fn expr_name(self, ast: &Ast<'_, 'id>) -> Key<'id, TsTypeQueryExprName> {
        Key::new(self.raw.expr_name(&ast.inner))
    }
    #[inline(always)]
    pub fn type_arguments(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsTypeParameterInstantiation>> {
        (self.raw.type_arguments(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn set_expr_name(self, ast: &mut Ast<'_, 'id>, expr_name: Key<'id, TsTypeQueryExprName>) {
        self.raw.set_expr_name(&mut ast.inner, (expr_name).raw);
    }
    #[inline(always)]
    pub fn set_type_arguments(
        self,
        ast: &mut Ast<'_, 'id>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
    ) {
        self.raw
            .set_type_arguments(&mut ast.inner, (type_arguments).map(Key::into_raw));
    }
}
impl<'id> Key<'id, TsImportType> {
    #[inline(always)]
    pub fn source(self, ast: &Ast<'_, 'id>) -> Key<'id, StringLiteral> {
        Key::new(self.raw.source(&ast.inner))
    }
    #[inline(always)]
    pub fn options(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Expr>> {
        (self.raw.options(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn qualifier(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsImportTypeQualifier>> {
        (self.raw.qualifier(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn type_arguments(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsTypeParameterInstantiation>> {
        (self.raw.type_arguments(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn set_source(self, ast: &mut Ast<'_, 'id>, source: Key<'id, StringLiteral>) {
        self.raw.set_source(&mut ast.inner, (source).raw);
    }
    #[inline(always)]
    pub fn set_options(self, ast: &mut Ast<'_, 'id>, options: Option<Key<'id, Expr>>) {
        self.raw
            .set_options(&mut ast.inner, (options).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_qualifier(
        self,
        ast: &mut Ast<'_, 'id>,
        qualifier: Option<Key<'id, TsImportTypeQualifier>>,
    ) {
        self.raw
            .set_qualifier(&mut ast.inner, (qualifier).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_type_arguments(
        self,
        ast: &mut Ast<'_, 'id>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
    ) {
        self.raw
            .set_type_arguments(&mut ast.inner, (type_arguments).map(Key::into_raw));
    }
}
impl<'id> Key<'id, TsTypeParameter> {
    #[inline(always)]
    pub fn name(self, ast: &Ast<'_, 'id>) -> Key<'id, BindingIdentifier> {
        Key::new(self.raw.name(&ast.inner))
    }
    #[inline(always)]
    pub fn constraint(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsType>> {
        (self.raw.constraint(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn default(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsType>> {
        (self.raw.default(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn r#in(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.r#in(&ast.inner)
    }
    #[inline(always)]
    pub fn out(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.out(&ast.inner)
    }
    #[inline(always)]
    pub fn r#const(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.r#const(&ast.inner)
    }
    #[inline(always)]
    pub fn set_name(self, ast: &mut Ast<'_, 'id>, name: Key<'id, BindingIdentifier>) {
        self.raw.set_name(&mut ast.inner, (name).raw);
    }
    #[inline(always)]
    pub fn set_constraint(self, ast: &mut Ast<'_, 'id>, constraint: Option<Key<'id, TsType>>) {
        self.raw
            .set_constraint(&mut ast.inner, (constraint).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_default(self, ast: &mut Ast<'_, 'id>, default: Option<Key<'id, TsType>>) {
        self.raw
            .set_default(&mut ast.inner, (default).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_in(self, ast: &mut Ast<'_, 'id>, r#in: bool) {
        self.raw.set_in(&mut ast.inner, r#in);
    }
    #[inline(always)]
    pub fn set_out(self, ast: &mut Ast<'_, 'id>, out: bool) {
        self.raw.set_out(&mut ast.inner, out);
    }
    #[inline(always)]
    pub fn set_const(self, ast: &mut Ast<'_, 'id>, r#const: bool) {
        self.raw.set_const(&mut ast.inner, r#const);
    }
}
impl<'id> Key<'id, TsTypeParameterDeclaration> {
    #[inline(always)]
    pub fn params(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<TsTypeParameter>> {
        Key::new(self.raw.params(&ast.inner))
    }
    #[inline(always)]
    pub fn set_params(self, ast: &mut Ast<'_, 'id>, params: Key<'id, SubRange<TsTypeParameter>>) {
        self.raw.set_params(&mut ast.inner, (params).raw);
    }
}
impl<'id> Key<'id, TsTypeParameterInstantiation> {
    #[inline(always)]
    pub fn params(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<TsType>> {
        Key::new(self.raw.params(&ast.inner))
    }
    #[inline(always)]
    pub fn set_params(self, ast: &mut Ast<'_, 'id>, params: Key<'id, SubRange<TsType>>) {
        self.raw.set_params(&mut ast.inner, (params).raw);
    }
}
impl<'id> Key<'id, TsLiteralType> {
    #[inline(always)]
    pub fn literal(self, ast: &Ast<'_, 'id>) -> Key<'id, TsLiteral> {
        Key::new(self.raw.literal(&ast.inner))
    }
    #[inline(always)]
    pub fn set_literal(self, ast: &mut Ast<'_, 'id>, literal: Key<'id, TsLiteral>) {
        self.raw.set_literal(&mut ast.inner, (literal).raw);
    }
}
impl<'id> Key<'id, TsTemplateLiteralType> {
    #[inline(always)]
    pub fn quasis(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<TemplateElement>> {
        Key::new(self.raw.quasis(&ast.inner))
    }
    #[inline(always)]
    pub fn types(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<TsType>> {
        Key::new(self.raw.types(&ast.inner))
    }
    #[inline(always)]
    pub fn set_quasis(self, ast: &mut Ast<'_, 'id>, quasis: Key<'id, SubRange<TemplateElement>>) {
        self.raw.set_quasis(&mut ast.inner, (quasis).raw);
    }
    #[inline(always)]
    pub fn set_types(self, ast: &mut Ast<'_, 'id>, types: Key<'id, SubRange<TsType>>) {
        self.raw.set_types(&mut ast.inner, (types).raw);
    }
}
impl<'id> Key<'id, TsArrayType> {
    #[inline(always)]
    pub fn element_type(self, ast: &Ast<'_, 'id>) -> Key<'id, TsType> {
        Key::new(self.raw.element_type(&ast.inner))
    }
    #[inline(always)]
    pub fn set_element_type(self, ast: &mut Ast<'_, 'id>, element_type: Key<'id, TsType>) {
        self.raw
            .set_element_type(&mut ast.inner, (element_type).raw);
    }
}
impl<'id> Key<'id, TsIndexedAccessType> {
    #[inline(always)]
    pub fn object_type(self, ast: &Ast<'_, 'id>) -> Key<'id, TsType> {
        Key::new(self.raw.object_type(&ast.inner))
    }
    #[inline(always)]
    pub fn index_type(self, ast: &Ast<'_, 'id>) -> Key<'id, TsType> {
        Key::new(self.raw.index_type(&ast.inner))
    }
    #[inline(always)]
    pub fn set_object_type(self, ast: &mut Ast<'_, 'id>, object_type: Key<'id, TsType>) {
        self.raw.set_object_type(&mut ast.inner, (object_type).raw);
    }
    #[inline(always)]
    pub fn set_index_type(self, ast: &mut Ast<'_, 'id>, index_type: Key<'id, TsType>) {
        self.raw.set_index_type(&mut ast.inner, (index_type).raw);
    }
}
impl<'id> Key<'id, TsTupleType> {
    #[inline(always)]
    pub fn element_types(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<TsTupleElement>> {
        Key::new(self.raw.element_types(&ast.inner))
    }
    #[inline(always)]
    pub fn set_element_types(
        self,
        ast: &mut Ast<'_, 'id>,
        element_types: Key<'id, SubRange<TsTupleElement>>,
    ) {
        self.raw
            .set_element_types(&mut ast.inner, (element_types).raw);
    }
}
impl<'id> Key<'id, TsNamedTupleMember> {
    #[inline(always)]
    pub fn label(self, ast: &Ast<'_, 'id>) -> Key<'id, IdentifierName> {
        Key::new(self.raw.label(&ast.inner))
    }
    #[inline(always)]
    pub fn element_type(self, ast: &Ast<'_, 'id>) -> Key<'id, TsType> {
        Key::new(self.raw.element_type(&ast.inner))
    }
    #[inline(always)]
    pub fn optional(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.optional(&ast.inner)
    }
    #[inline(always)]
    pub fn set_label(self, ast: &mut Ast<'_, 'id>, label: Key<'id, IdentifierName>) {
        self.raw.set_label(&mut ast.inner, (label).raw);
    }
    #[inline(always)]
    pub fn set_element_type(self, ast: &mut Ast<'_, 'id>, element_type: Key<'id, TsType>) {
        self.raw
            .set_element_type(&mut ast.inner, (element_type).raw);
    }
    #[inline(always)]
    pub fn set_optional(self, ast: &mut Ast<'_, 'id>, optional: bool) {
        self.raw.set_optional(&mut ast.inner, optional);
    }
}
impl<'id> Key<'id, TsOptionalType> {
    #[inline(always)]
    pub fn type_annotation(self, ast: &Ast<'_, 'id>) -> Key<'id, TsType> {
        Key::new(self.raw.type_annotation(&ast.inner))
    }
    #[inline(always)]
    pub fn set_type_annotation(self, ast: &mut Ast<'_, 'id>, type_annotation: Key<'id, TsType>) {
        self.raw
            .set_type_annotation(&mut ast.inner, (type_annotation).raw);
    }
}
impl<'id> Key<'id, TsRestType> {
    #[inline(always)]
    pub fn type_annotation(self, ast: &Ast<'_, 'id>) -> Key<'id, TsTupleElement> {
        Key::new(self.raw.type_annotation(&ast.inner))
    }
    #[inline(always)]
    pub fn set_type_annotation(
        self,
        ast: &mut Ast<'_, 'id>,
        type_annotation: Key<'id, TsTupleElement>,
    ) {
        self.raw
            .set_type_annotation(&mut ast.inner, (type_annotation).raw);
    }
}
impl<'id> Key<'id, TsJsDocNullableType> {
    #[inline(always)]
    pub fn type_annotation(self, ast: &Ast<'_, 'id>) -> Key<'id, TsType> {
        Key::new(self.raw.type_annotation(&ast.inner))
    }
    #[inline(always)]
    pub fn postfix(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.postfix(&ast.inner)
    }
    #[inline(always)]
    pub fn set_type_annotation(self, ast: &mut Ast<'_, 'id>, type_annotation: Key<'id, TsType>) {
        self.raw
            .set_type_annotation(&mut ast.inner, (type_annotation).raw);
    }
    #[inline(always)]
    pub fn set_postfix(self, ast: &mut Ast<'_, 'id>, postfix: bool) {
        self.raw.set_postfix(&mut ast.inner, postfix);
    }
}
impl<'id> Key<'id, TsJsDocNonNullableType> {
    #[inline(always)]
    pub fn type_annotation(self, ast: &Ast<'_, 'id>) -> Key<'id, TsType> {
        Key::new(self.raw.type_annotation(&ast.inner))
    }
    #[inline(always)]
    pub fn postfix(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.postfix(&ast.inner)
    }
    #[inline(always)]
    pub fn set_type_annotation(self, ast: &mut Ast<'_, 'id>, type_annotation: Key<'id, TsType>) {
        self.raw
            .set_type_annotation(&mut ast.inner, (type_annotation).raw);
    }
    #[inline(always)]
    pub fn set_postfix(self, ast: &mut Ast<'_, 'id>, postfix: bool) {
        self.raw.set_postfix(&mut ast.inner, postfix);
    }
}
impl<'id> Key<'id, TsJsDocUnknownType> {}
impl<'id> Key<'id, TsUnionType> {
    #[inline(always)]
    pub fn types(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<TsType>> {
        Key::new(self.raw.types(&ast.inner))
    }
    #[inline(always)]
    pub fn set_types(self, ast: &mut Ast<'_, 'id>, types: Key<'id, SubRange<TsType>>) {
        self.raw.set_types(&mut ast.inner, (types).raw);
    }
}
impl<'id> Key<'id, TsIntersectionType> {
    #[inline(always)]
    pub fn types(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<TsType>> {
        Key::new(self.raw.types(&ast.inner))
    }
    #[inline(always)]
    pub fn set_types(self, ast: &mut Ast<'_, 'id>, types: Key<'id, SubRange<TsType>>) {
        self.raw.set_types(&mut ast.inner, (types).raw);
    }
}
impl<'id> Key<'id, TsConditionalType> {
    #[inline(always)]
    pub fn check_type(self, ast: &Ast<'_, 'id>) -> Key<'id, TsType> {
        Key::new(self.raw.check_type(&ast.inner))
    }
    #[inline(always)]
    pub fn extends_type(self, ast: &Ast<'_, 'id>) -> Key<'id, TsType> {
        Key::new(self.raw.extends_type(&ast.inner))
    }
    #[inline(always)]
    pub fn true_type(self, ast: &Ast<'_, 'id>) -> Key<'id, TsType> {
        Key::new(self.raw.true_type(&ast.inner))
    }
    #[inline(always)]
    pub fn false_type(self, ast: &Ast<'_, 'id>) -> Key<'id, TsType> {
        Key::new(self.raw.false_type(&ast.inner))
    }
    #[inline(always)]
    pub fn set_check_type(self, ast: &mut Ast<'_, 'id>, check_type: Key<'id, TsType>) {
        self.raw.set_check_type(&mut ast.inner, (check_type).raw);
    }
    #[inline(always)]
    pub fn set_extends_type(self, ast: &mut Ast<'_, 'id>, extends_type: Key<'id, TsType>) {
        self.raw
            .set_extends_type(&mut ast.inner, (extends_type).raw);
    }
    #[inline(always)]
    pub fn set_true_type(self, ast: &mut Ast<'_, 'id>, true_type: Key<'id, TsType>) {
        self.raw.set_true_type(&mut ast.inner, (true_type).raw);
    }
    #[inline(always)]
    pub fn set_false_type(self, ast: &mut Ast<'_, 'id>, false_type: Key<'id, TsType>) {
        self.raw.set_false_type(&mut ast.inner, (false_type).raw);
    }
}
impl<'id> Key<'id, TsInferType> {
    #[inline(always)]
    pub fn type_parameter(self, ast: &Ast<'_, 'id>) -> Key<'id, TsTypeParameter> {
        Key::new(self.raw.type_parameter(&ast.inner))
    }
    #[inline(always)]
    pub fn set_type_parameter(
        self,
        ast: &mut Ast<'_, 'id>,
        type_parameter: Key<'id, TsTypeParameter>,
    ) {
        self.raw
            .set_type_parameter(&mut ast.inner, (type_parameter).raw);
    }
}
impl<'id> Key<'id, TsTypeOperator> {
    #[inline(always)]
    pub fn operator(self, ast: &Ast<'_, 'id>) -> TsTypeOperatorKind {
        self.raw.operator(&ast.inner)
    }
    #[inline(always)]
    pub fn type_annotation(self, ast: &Ast<'_, 'id>) -> Key<'id, TsType> {
        Key::new(self.raw.type_annotation(&ast.inner))
    }
    #[inline(always)]
    pub fn set_operator(self, ast: &mut Ast<'_, 'id>, operator: TsTypeOperatorKind) {
        self.raw.set_operator(&mut ast.inner, operator);
    }
    #[inline(always)]
    pub fn set_type_annotation(self, ast: &mut Ast<'_, 'id>, type_annotation: Key<'id, TsType>) {
        self.raw
            .set_type_annotation(&mut ast.inner, (type_annotation).raw);
    }
}
impl<'id> Key<'id, TsParenthesizedType> {
    #[inline(always)]
    pub fn type_annotation(self, ast: &Ast<'_, 'id>) -> Key<'id, TsType> {
        Key::new(self.raw.type_annotation(&ast.inner))
    }
    #[inline(always)]
    pub fn set_type_annotation(self, ast: &mut Ast<'_, 'id>, type_annotation: Key<'id, TsType>) {
        self.raw
            .set_type_annotation(&mut ast.inner, (type_annotation).raw);
    }
}
impl<'id> Key<'id, TsFunctionType> {
    #[inline(always)]
    pub fn type_parameters(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsTypeParameterDeclaration>> {
        (self.raw.type_parameters(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn this_param(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsThisParameter>> {
        (self.raw.this_param(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn params(self, ast: &Ast<'_, 'id>) -> Key<'id, FormalParameters> {
        Key::new(self.raw.params(&ast.inner))
    }
    #[inline(always)]
    pub fn return_type(self, ast: &Ast<'_, 'id>) -> Key<'id, TsTypeAnnotation> {
        Key::new(self.raw.return_type(&ast.inner))
    }
    #[inline(always)]
    pub fn set_type_parameters(
        self,
        ast: &mut Ast<'_, 'id>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
    ) {
        self.raw
            .set_type_parameters(&mut ast.inner, (type_parameters).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_this_param(
        self,
        ast: &mut Ast<'_, 'id>,
        this_param: Option<Key<'id, TsThisParameter>>,
    ) {
        self.raw
            .set_this_param(&mut ast.inner, (this_param).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_params(self, ast: &mut Ast<'_, 'id>, params: Key<'id, FormalParameters>) {
        self.raw.set_params(&mut ast.inner, (params).raw);
    }
    #[inline(always)]
    pub fn set_return_type(self, ast: &mut Ast<'_, 'id>, return_type: Key<'id, TsTypeAnnotation>) {
        self.raw.set_return_type(&mut ast.inner, (return_type).raw);
    }
}
impl<'id> Key<'id, TsConstructorType> {
    #[inline(always)]
    pub fn type_parameters(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsTypeParameterDeclaration>> {
        (self.raw.type_parameters(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn params(self, ast: &Ast<'_, 'id>) -> Key<'id, FormalParameters> {
        Key::new(self.raw.params(&ast.inner))
    }
    #[inline(always)]
    pub fn return_type(self, ast: &Ast<'_, 'id>) -> Key<'id, TsTypeAnnotation> {
        Key::new(self.raw.return_type(&ast.inner))
    }
    #[inline(always)]
    pub fn r#abstract(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.r#abstract(&ast.inner)
    }
    #[inline(always)]
    pub fn set_type_parameters(
        self,
        ast: &mut Ast<'_, 'id>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
    ) {
        self.raw
            .set_type_parameters(&mut ast.inner, (type_parameters).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_params(self, ast: &mut Ast<'_, 'id>, params: Key<'id, FormalParameters>) {
        self.raw.set_params(&mut ast.inner, (params).raw);
    }
    #[inline(always)]
    pub fn set_return_type(self, ast: &mut Ast<'_, 'id>, return_type: Key<'id, TsTypeAnnotation>) {
        self.raw.set_return_type(&mut ast.inner, (return_type).raw);
    }
    #[inline(always)]
    pub fn set_abstract(self, ast: &mut Ast<'_, 'id>, r#abstract: bool) {
        self.raw.set_abstract(&mut ast.inner, r#abstract);
    }
}
impl<'id> Key<'id, TsTypePredicate> {
    #[inline(always)]
    pub fn parameter_name(self, ast: &Ast<'_, 'id>) -> Key<'id, TsTypePredicateName> {
        Key::new(self.raw.parameter_name(&ast.inner))
    }
    #[inline(always)]
    pub fn type_annotation(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypeAnnotation>> {
        (self.raw.type_annotation(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn asserts(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.asserts(&ast.inner)
    }
    #[inline(always)]
    pub fn set_parameter_name(
        self,
        ast: &mut Ast<'_, 'id>,
        parameter_name: Key<'id, TsTypePredicateName>,
    ) {
        self.raw
            .set_parameter_name(&mut ast.inner, (parameter_name).raw);
    }
    #[inline(always)]
    pub fn set_type_annotation(
        self,
        ast: &mut Ast<'_, 'id>,
        type_annotation: Option<Key<'id, TsTypeAnnotation>>,
    ) {
        self.raw
            .set_type_annotation(&mut ast.inner, (type_annotation).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_asserts(self, ast: &mut Ast<'_, 'id>, asserts: bool) {
        self.raw.set_asserts(&mut ast.inner, asserts);
    }
}
impl<'id> Key<'id, TsTypeLiteral> {
    #[inline(always)]
    pub fn members(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<TsTypeElement>> {
        Key::new(self.raw.members(&ast.inner))
    }
    #[inline(always)]
    pub fn set_members(self, ast: &mut Ast<'_, 'id>, members: Key<'id, SubRange<TsTypeElement>>) {
        self.raw.set_members(&mut ast.inner, (members).raw);
    }
}
impl<'id> Key<'id, TsMappedType> {
    #[inline(always)]
    pub fn key(self, ast: &Ast<'_, 'id>) -> Key<'id, BindingIdentifier> {
        Key::new(self.raw.key(&ast.inner))
    }
    #[inline(always)]
    pub fn constraint(self, ast: &Ast<'_, 'id>) -> Key<'id, TsType> {
        Key::new(self.raw.constraint(&ast.inner))
    }
    #[inline(always)]
    pub fn name_type(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsType>> {
        (self.raw.name_type(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn type_annotation(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsType>> {
        (self.raw.type_annotation(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn optional(self, ast: &Ast<'_, 'id>) -> TsMappedTypeModifier {
        self.raw.optional(&ast.inner)
    }
    #[inline(always)]
    pub fn readonly(self, ast: &Ast<'_, 'id>) -> TsMappedTypeModifier {
        self.raw.readonly(&ast.inner)
    }
    #[inline(always)]
    pub fn set_key(self, ast: &mut Ast<'_, 'id>, key: Key<'id, BindingIdentifier>) {
        self.raw.set_key(&mut ast.inner, (key).raw);
    }
    #[inline(always)]
    pub fn set_constraint(self, ast: &mut Ast<'_, 'id>, constraint: Key<'id, TsType>) {
        self.raw.set_constraint(&mut ast.inner, (constraint).raw);
    }
    #[inline(always)]
    pub fn set_name_type(self, ast: &mut Ast<'_, 'id>, name_type: Option<Key<'id, TsType>>) {
        self.raw
            .set_name_type(&mut ast.inner, (name_type).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_type_annotation(
        self,
        ast: &mut Ast<'_, 'id>,
        type_annotation: Option<Key<'id, TsType>>,
    ) {
        self.raw
            .set_type_annotation(&mut ast.inner, (type_annotation).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_optional(self, ast: &mut Ast<'_, 'id>, optional: TsMappedTypeModifier) {
        self.raw.set_optional(&mut ast.inner, optional);
    }
    #[inline(always)]
    pub fn set_readonly(self, ast: &mut Ast<'_, 'id>, readonly: TsMappedTypeModifier) {
        self.raw.set_readonly(&mut ast.inner, readonly);
    }
}
impl<'id> Key<'id, TsPropertySignature> {
    #[inline(always)]
    pub fn key(self, ast: &Ast<'_, 'id>) -> Key<'id, PropertyKey> {
        Key::new(self.raw.key(&ast.inner))
    }
    #[inline(always)]
    pub fn type_annotation(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypeAnnotation>> {
        (self.raw.type_annotation(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn computed(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.computed(&ast.inner)
    }
    #[inline(always)]
    pub fn optional(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.optional(&ast.inner)
    }
    #[inline(always)]
    pub fn readonly(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.readonly(&ast.inner)
    }
    #[inline(always)]
    pub fn set_key(self, ast: &mut Ast<'_, 'id>, key: Key<'id, PropertyKey>) {
        self.raw.set_key(&mut ast.inner, (key).raw);
    }
    #[inline(always)]
    pub fn set_type_annotation(
        self,
        ast: &mut Ast<'_, 'id>,
        type_annotation: Option<Key<'id, TsTypeAnnotation>>,
    ) {
        self.raw
            .set_type_annotation(&mut ast.inner, (type_annotation).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_computed(self, ast: &mut Ast<'_, 'id>, computed: bool) {
        self.raw.set_computed(&mut ast.inner, computed);
    }
    #[inline(always)]
    pub fn set_optional(self, ast: &mut Ast<'_, 'id>, optional: bool) {
        self.raw.set_optional(&mut ast.inner, optional);
    }
    #[inline(always)]
    pub fn set_readonly(self, ast: &mut Ast<'_, 'id>, readonly: bool) {
        self.raw.set_readonly(&mut ast.inner, readonly);
    }
}
impl<'id> Key<'id, TsMethodSignature> {
    #[inline(always)]
    pub fn key(self, ast: &Ast<'_, 'id>) -> Key<'id, PropertyKey> {
        Key::new(self.raw.key(&ast.inner))
    }
    #[inline(always)]
    pub fn type_parameters(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsTypeParameterDeclaration>> {
        (self.raw.type_parameters(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn this_param(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsThisParameter>> {
        (self.raw.this_param(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn params(self, ast: &Ast<'_, 'id>) -> Key<'id, FormalParameters> {
        Key::new(self.raw.params(&ast.inner))
    }
    #[inline(always)]
    pub fn return_type(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypeAnnotation>> {
        (self.raw.return_type(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn kind(self, ast: &Ast<'_, 'id>) -> TsMethodSignatureKind {
        self.raw.kind(&ast.inner)
    }
    #[inline(always)]
    pub fn computed(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.computed(&ast.inner)
    }
    #[inline(always)]
    pub fn optional(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.optional(&ast.inner)
    }
    #[inline(always)]
    pub fn set_key(self, ast: &mut Ast<'_, 'id>, key: Key<'id, PropertyKey>) {
        self.raw.set_key(&mut ast.inner, (key).raw);
    }
    #[inline(always)]
    pub fn set_type_parameters(
        self,
        ast: &mut Ast<'_, 'id>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
    ) {
        self.raw
            .set_type_parameters(&mut ast.inner, (type_parameters).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_this_param(
        self,
        ast: &mut Ast<'_, 'id>,
        this_param: Option<Key<'id, TsThisParameter>>,
    ) {
        self.raw
            .set_this_param(&mut ast.inner, (this_param).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_params(self, ast: &mut Ast<'_, 'id>, params: Key<'id, FormalParameters>) {
        self.raw.set_params(&mut ast.inner, (params).raw);
    }
    #[inline(always)]
    pub fn set_return_type(
        self,
        ast: &mut Ast<'_, 'id>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
    ) {
        self.raw
            .set_return_type(&mut ast.inner, (return_type).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_kind(self, ast: &mut Ast<'_, 'id>, kind: TsMethodSignatureKind) {
        self.raw.set_kind(&mut ast.inner, kind);
    }
    #[inline(always)]
    pub fn set_computed(self, ast: &mut Ast<'_, 'id>, computed: bool) {
        self.raw.set_computed(&mut ast.inner, computed);
    }
    #[inline(always)]
    pub fn set_optional(self, ast: &mut Ast<'_, 'id>, optional: bool) {
        self.raw.set_optional(&mut ast.inner, optional);
    }
}
impl<'id> Key<'id, TsCallSignatureDeclaration> {
    #[inline(always)]
    pub fn type_parameters(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsTypeParameterDeclaration>> {
        (self.raw.type_parameters(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn this_param(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsThisParameter>> {
        (self.raw.this_param(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn params(self, ast: &Ast<'_, 'id>) -> Key<'id, FormalParameters> {
        Key::new(self.raw.params(&ast.inner))
    }
    #[inline(always)]
    pub fn return_type(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypeAnnotation>> {
        (self.raw.return_type(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn set_type_parameters(
        self,
        ast: &mut Ast<'_, 'id>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
    ) {
        self.raw
            .set_type_parameters(&mut ast.inner, (type_parameters).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_this_param(
        self,
        ast: &mut Ast<'_, 'id>,
        this_param: Option<Key<'id, TsThisParameter>>,
    ) {
        self.raw
            .set_this_param(&mut ast.inner, (this_param).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_params(self, ast: &mut Ast<'_, 'id>, params: Key<'id, FormalParameters>) {
        self.raw.set_params(&mut ast.inner, (params).raw);
    }
    #[inline(always)]
    pub fn set_return_type(
        self,
        ast: &mut Ast<'_, 'id>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
    ) {
        self.raw
            .set_return_type(&mut ast.inner, (return_type).map(Key::into_raw));
    }
}
impl<'id> Key<'id, TsConstructSignatureDeclaration> {
    #[inline(always)]
    pub fn type_parameters(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsTypeParameterDeclaration>> {
        (self.raw.type_parameters(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn params(self, ast: &Ast<'_, 'id>) -> Key<'id, FormalParameters> {
        Key::new(self.raw.params(&ast.inner))
    }
    #[inline(always)]
    pub fn return_type(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypeAnnotation>> {
        (self.raw.return_type(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn set_type_parameters(
        self,
        ast: &mut Ast<'_, 'id>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
    ) {
        self.raw
            .set_type_parameters(&mut ast.inner, (type_parameters).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_params(self, ast: &mut Ast<'_, 'id>, params: Key<'id, FormalParameters>) {
        self.raw.set_params(&mut ast.inner, (params).raw);
    }
    #[inline(always)]
    pub fn set_return_type(
        self,
        ast: &mut Ast<'_, 'id>,
        return_type: Option<Key<'id, TsTypeAnnotation>>,
    ) {
        self.raw
            .set_return_type(&mut ast.inner, (return_type).map(Key::into_raw));
    }
}
impl<'id> Key<'id, TsIndexSignature> {
    #[inline(always)]
    pub fn parameters(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<TsIndexSignatureParameter>> {
        Key::new(self.raw.parameters(&ast.inner))
    }
    #[inline(always)]
    pub fn type_annotation(self, ast: &Ast<'_, 'id>) -> Key<'id, TsTypeAnnotation> {
        Key::new(self.raw.type_annotation(&ast.inner))
    }
    #[inline(always)]
    pub fn readonly(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.readonly(&ast.inner)
    }
    #[inline(always)]
    pub fn r#static(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.r#static(&ast.inner)
    }
    #[inline(always)]
    pub fn set_parameters(
        self,
        ast: &mut Ast<'_, 'id>,
        parameters: Key<'id, SubRange<TsIndexSignatureParameter>>,
    ) {
        self.raw.set_parameters(&mut ast.inner, (parameters).raw);
    }
    #[inline(always)]
    pub fn set_type_annotation(
        self,
        ast: &mut Ast<'_, 'id>,
        type_annotation: Key<'id, TsTypeAnnotation>,
    ) {
        self.raw
            .set_type_annotation(&mut ast.inner, (type_annotation).raw);
    }
    #[inline(always)]
    pub fn set_readonly(self, ast: &mut Ast<'_, 'id>, readonly: bool) {
        self.raw.set_readonly(&mut ast.inner, readonly);
    }
    #[inline(always)]
    pub fn set_static(self, ast: &mut Ast<'_, 'id>, r#static: bool) {
        self.raw.set_static(&mut ast.inner, r#static);
    }
}
impl<'id> Key<'id, TsTypeAliasDeclaration> {
    #[inline(always)]
    pub fn id(self, ast: &Ast<'_, 'id>) -> Key<'id, BindingIdentifier> {
        Key::new(self.raw.id(&ast.inner))
    }
    #[inline(always)]
    pub fn type_parameters(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsTypeParameterDeclaration>> {
        (self.raw.type_parameters(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn type_annotation(self, ast: &Ast<'_, 'id>) -> Key<'id, TsType> {
        Key::new(self.raw.type_annotation(&ast.inner))
    }
    #[inline(always)]
    pub fn declare(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.declare(&ast.inner)
    }
    #[inline(always)]
    pub fn set_id(self, ast: &mut Ast<'_, 'id>, id: Key<'id, BindingIdentifier>) {
        self.raw.set_id(&mut ast.inner, (id).raw);
    }
    #[inline(always)]
    pub fn set_type_parameters(
        self,
        ast: &mut Ast<'_, 'id>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
    ) {
        self.raw
            .set_type_parameters(&mut ast.inner, (type_parameters).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_type_annotation(self, ast: &mut Ast<'_, 'id>, type_annotation: Key<'id, TsType>) {
        self.raw
            .set_type_annotation(&mut ast.inner, (type_annotation).raw);
    }
    #[inline(always)]
    pub fn set_declare(self, ast: &mut Ast<'_, 'id>, declare: bool) {
        self.raw.set_declare(&mut ast.inner, declare);
    }
}
impl<'id> Key<'id, TsInterfaceDeclaration> {
    #[inline(always)]
    pub fn id(self, ast: &Ast<'_, 'id>) -> Key<'id, BindingIdentifier> {
        Key::new(self.raw.id(&ast.inner))
    }
    #[inline(always)]
    pub fn type_parameters(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsTypeParameterDeclaration>> {
        (self.raw.type_parameters(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn extends(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<TsInterfaceHeritage>> {
        Key::new(self.raw.extends(&ast.inner))
    }
    #[inline(always)]
    pub fn body(self, ast: &Ast<'_, 'id>) -> Key<'id, TsInterfaceBody> {
        Key::new(self.raw.body(&ast.inner))
    }
    #[inline(always)]
    pub fn declare(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.declare(&ast.inner)
    }
    #[inline(always)]
    pub fn set_id(self, ast: &mut Ast<'_, 'id>, id: Key<'id, BindingIdentifier>) {
        self.raw.set_id(&mut ast.inner, (id).raw);
    }
    #[inline(always)]
    pub fn set_type_parameters(
        self,
        ast: &mut Ast<'_, 'id>,
        type_parameters: Option<Key<'id, TsTypeParameterDeclaration>>,
    ) {
        self.raw
            .set_type_parameters(&mut ast.inner, (type_parameters).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_extends(
        self,
        ast: &mut Ast<'_, 'id>,
        extends: Key<'id, SubRange<TsInterfaceHeritage>>,
    ) {
        self.raw.set_extends(&mut ast.inner, (extends).raw);
    }
    #[inline(always)]
    pub fn set_body(self, ast: &mut Ast<'_, 'id>, body: Key<'id, TsInterfaceBody>) {
        self.raw.set_body(&mut ast.inner, (body).raw);
    }
    #[inline(always)]
    pub fn set_declare(self, ast: &mut Ast<'_, 'id>, declare: bool) {
        self.raw.set_declare(&mut ast.inner, declare);
    }
}
impl<'id> Key<'id, TsInterfaceBody> {
    #[inline(always)]
    pub fn body(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<TsTypeElement>> {
        Key::new(self.raw.body(&ast.inner))
    }
    #[inline(always)]
    pub fn set_body(self, ast: &mut Ast<'_, 'id>, body: Key<'id, SubRange<TsTypeElement>>) {
        self.raw.set_body(&mut ast.inner, (body).raw);
    }
}
impl<'id> Key<'id, TsInterfaceHeritage> {
    #[inline(always)]
    pub fn expression(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.expression(&ast.inner))
    }
    #[inline(always)]
    pub fn type_arguments(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsTypeParameterInstantiation>> {
        (self.raw.type_arguments(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn set_expression(self, ast: &mut Ast<'_, 'id>, expression: Key<'id, Expr>) {
        self.raw.set_expression(&mut ast.inner, (expression).raw);
    }
    #[inline(always)]
    pub fn set_type_arguments(
        self,
        ast: &mut Ast<'_, 'id>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
    ) {
        self.raw
            .set_type_arguments(&mut ast.inner, (type_arguments).map(Key::into_raw));
    }
}
impl<'id> Key<'id, TsClassImplements> {
    #[inline(always)]
    pub fn expression(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.expression(&ast.inner))
    }
    #[inline(always)]
    pub fn type_arguments(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsTypeParameterInstantiation>> {
        (self.raw.type_arguments(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn set_expression(self, ast: &mut Ast<'_, 'id>, expression: Key<'id, Expr>) {
        self.raw.set_expression(&mut ast.inner, (expression).raw);
    }
    #[inline(always)]
    pub fn set_type_arguments(
        self,
        ast: &mut Ast<'_, 'id>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
    ) {
        self.raw
            .set_type_arguments(&mut ast.inner, (type_arguments).map(Key::into_raw));
    }
}
impl<'id> Key<'id, TsEnumDeclaration> {
    #[inline(always)]
    pub fn id(self, ast: &Ast<'_, 'id>) -> Key<'id, BindingIdentifier> {
        Key::new(self.raw.id(&ast.inner))
    }
    #[inline(always)]
    pub fn body(self, ast: &Ast<'_, 'id>) -> Key<'id, TsEnumBody> {
        Key::new(self.raw.body(&ast.inner))
    }
    #[inline(always)]
    pub fn is_const(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_const(&ast.inner)
    }
    #[inline(always)]
    pub fn declare(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.declare(&ast.inner)
    }
    #[inline(always)]
    pub fn set_id(self, ast: &mut Ast<'_, 'id>, id: Key<'id, BindingIdentifier>) {
        self.raw.set_id(&mut ast.inner, (id).raw);
    }
    #[inline(always)]
    pub fn set_body(self, ast: &mut Ast<'_, 'id>, body: Key<'id, TsEnumBody>) {
        self.raw.set_body(&mut ast.inner, (body).raw);
    }
    #[inline(always)]
    pub fn set_is_const(self, ast: &mut Ast<'_, 'id>, is_const: bool) {
        self.raw.set_is_const(&mut ast.inner, is_const);
    }
    #[inline(always)]
    pub fn set_declare(self, ast: &mut Ast<'_, 'id>, declare: bool) {
        self.raw.set_declare(&mut ast.inner, declare);
    }
}
impl<'id> Key<'id, TsEnumBody> {
    #[inline(always)]
    pub fn members(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<TsEnumMember>> {
        Key::new(self.raw.members(&ast.inner))
    }
    #[inline(always)]
    pub fn set_members(self, ast: &mut Ast<'_, 'id>, members: Key<'id, SubRange<TsEnumMember>>) {
        self.raw.set_members(&mut ast.inner, (members).raw);
    }
}
impl<'id> Key<'id, TsEnumMember> {
    #[inline(always)]
    pub fn id(self, ast: &Ast<'_, 'id>) -> Key<'id, TsEnumMemberName> {
        Key::new(self.raw.id(&ast.inner))
    }
    #[inline(always)]
    pub fn initializer(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Expr>> {
        (self.raw.initializer(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn computed(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.computed(&ast.inner)
    }
    #[inline(always)]
    pub fn set_id(self, ast: &mut Ast<'_, 'id>, id: Key<'id, TsEnumMemberName>) {
        self.raw.set_id(&mut ast.inner, (id).raw);
    }
    #[inline(always)]
    pub fn set_initializer(self, ast: &mut Ast<'_, 'id>, initializer: Option<Key<'id, Expr>>) {
        self.raw
            .set_initializer(&mut ast.inner, (initializer).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_computed(self, ast: &mut Ast<'_, 'id>, computed: bool) {
        self.raw.set_computed(&mut ast.inner, computed);
    }
}
impl<'id> Key<'id, TsModuleDeclaration> {
    #[inline(always)]
    pub fn id(self, ast: &Ast<'_, 'id>) -> Key<'id, TsModuleName> {
        Key::new(self.raw.id(&ast.inner))
    }
    #[inline(always)]
    pub fn attributes(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypeLiteral>> {
        (self.raw.attributes(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn body(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsModuleBody>> {
        (self.raw.body(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn kind(self, ast: &Ast<'_, 'id>) -> TsModuleDeclarationKind {
        self.raw.kind(&ast.inner)
    }
    #[inline(always)]
    pub fn declare(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.declare(&ast.inner)
    }
    #[inline(always)]
    pub fn set_id(self, ast: &mut Ast<'_, 'id>, id: Key<'id, TsModuleName>) {
        self.raw.set_id(&mut ast.inner, (id).raw);
    }
    #[inline(always)]
    pub fn set_attributes(
        self,
        ast: &mut Ast<'_, 'id>,
        attributes: Option<Key<'id, TsTypeLiteral>>,
    ) {
        self.raw
            .set_attributes(&mut ast.inner, (attributes).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_body(self, ast: &mut Ast<'_, 'id>, body: Option<Key<'id, TsModuleBody>>) {
        self.raw.set_body(&mut ast.inner, (body).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_kind(self, ast: &mut Ast<'_, 'id>, kind: TsModuleDeclarationKind) {
        self.raw.set_kind(&mut ast.inner, kind);
    }
    #[inline(always)]
    pub fn set_declare(self, ast: &mut Ast<'_, 'id>, declare: bool) {
        self.raw.set_declare(&mut ast.inner, declare);
    }
}
impl<'id> Key<'id, TsModuleBlock> {
    #[inline(always)]
    pub fn directives(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<Directive>> {
        Key::new(self.raw.directives(&ast.inner))
    }
    #[inline(always)]
    pub fn body(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<Stmt>> {
        Key::new(self.raw.body(&ast.inner))
    }
    #[inline(always)]
    pub fn set_directives(self, ast: &mut Ast<'_, 'id>, directives: Key<'id, SubRange<Directive>>) {
        self.raw.set_directives(&mut ast.inner, (directives).raw);
    }
    #[inline(always)]
    pub fn set_body(self, ast: &mut Ast<'_, 'id>, body: Key<'id, SubRange<Stmt>>) {
        self.raw.set_body(&mut ast.inner, (body).raw);
    }
}
impl<'id> Key<'id, TsGlobalDeclaration> {
    #[inline(always)]
    pub fn id(self, ast: &Ast<'_, 'id>) -> Key<'id, IdentifierName> {
        Key::new(self.raw.id(&ast.inner))
    }
    #[inline(always)]
    pub fn body(self, ast: &Ast<'_, 'id>) -> Key<'id, TsModuleBlock> {
        Key::new(self.raw.body(&ast.inner))
    }
    #[inline(always)]
    pub fn declare(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.declare(&ast.inner)
    }
    #[inline(always)]
    pub fn set_id(self, ast: &mut Ast<'_, 'id>, id: Key<'id, IdentifierName>) {
        self.raw.set_id(&mut ast.inner, (id).raw);
    }
    #[inline(always)]
    pub fn set_body(self, ast: &mut Ast<'_, 'id>, body: Key<'id, TsModuleBlock>) {
        self.raw.set_body(&mut ast.inner, (body).raw);
    }
    #[inline(always)]
    pub fn set_declare(self, ast: &mut Ast<'_, 'id>, declare: bool) {
        self.raw.set_declare(&mut ast.inner, declare);
    }
}
impl<'id> Key<'id, TsParameterProperty> {
    #[inline(always)]
    pub fn decorators(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<Decorator>> {
        Key::new(self.raw.decorators(&ast.inner))
    }
    #[inline(always)]
    pub fn parameter(self, ast: &Ast<'_, 'id>) -> Key<'id, FormalParameter> {
        Key::new(self.raw.parameter(&ast.inner))
    }
    #[inline(always)]
    pub fn r#override(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.r#override(&ast.inner)
    }
    #[inline(always)]
    pub fn readonly(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.readonly(&ast.inner)
    }
    #[inline(always)]
    pub fn accessibility(self, ast: &Ast<'_, 'id>) -> Accessibility {
        self.raw.accessibility(&ast.inner)
    }
    #[inline(always)]
    pub fn set_decorators(self, ast: &mut Ast<'_, 'id>, decorators: Key<'id, SubRange<Decorator>>) {
        self.raw.set_decorators(&mut ast.inner, (decorators).raw);
    }
    #[inline(always)]
    pub fn set_parameter(self, ast: &mut Ast<'_, 'id>, parameter: Key<'id, FormalParameter>) {
        self.raw.set_parameter(&mut ast.inner, (parameter).raw);
    }
    #[inline(always)]
    pub fn set_override(self, ast: &mut Ast<'_, 'id>, r#override: bool) {
        self.raw.set_override(&mut ast.inner, r#override);
    }
    #[inline(always)]
    pub fn set_readonly(self, ast: &mut Ast<'_, 'id>, readonly: bool) {
        self.raw.set_readonly(&mut ast.inner, readonly);
    }
    #[inline(always)]
    pub fn set_accessibility(self, ast: &mut Ast<'_, 'id>, accessibility: Accessibility) {
        self.raw.set_accessibility(&mut ast.inner, accessibility);
    }
}
impl<'id> Key<'id, TsThisParameter> {
    #[inline(always)]
    pub fn type_annotation(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, TsTypeAnnotation>> {
        (self.raw.type_annotation(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn set_type_annotation(
        self,
        ast: &mut Ast<'_, 'id>,
        type_annotation: Option<Key<'id, TsTypeAnnotation>>,
    ) {
        self.raw
            .set_type_annotation(&mut ast.inner, (type_annotation).map(Key::into_raw));
    }
}
impl<'id> Key<'id, TsAsExpression> {
    #[inline(always)]
    pub fn expression(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.expression(&ast.inner))
    }
    #[inline(always)]
    pub fn type_annotation(self, ast: &Ast<'_, 'id>) -> Key<'id, TsType> {
        Key::new(self.raw.type_annotation(&ast.inner))
    }
    #[inline(always)]
    pub fn set_expression(self, ast: &mut Ast<'_, 'id>, expression: Key<'id, Expr>) {
        self.raw.set_expression(&mut ast.inner, (expression).raw);
    }
    #[inline(always)]
    pub fn set_type_annotation(self, ast: &mut Ast<'_, 'id>, type_annotation: Key<'id, TsType>) {
        self.raw
            .set_type_annotation(&mut ast.inner, (type_annotation).raw);
    }
}
impl<'id> Key<'id, TsSatisfiesExpression> {
    #[inline(always)]
    pub fn expression(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.expression(&ast.inner))
    }
    #[inline(always)]
    pub fn type_annotation(self, ast: &Ast<'_, 'id>) -> Key<'id, TsType> {
        Key::new(self.raw.type_annotation(&ast.inner))
    }
    #[inline(always)]
    pub fn set_expression(self, ast: &mut Ast<'_, 'id>, expression: Key<'id, Expr>) {
        self.raw.set_expression(&mut ast.inner, (expression).raw);
    }
    #[inline(always)]
    pub fn set_type_annotation(self, ast: &mut Ast<'_, 'id>, type_annotation: Key<'id, TsType>) {
        self.raw
            .set_type_annotation(&mut ast.inner, (type_annotation).raw);
    }
}
impl<'id> Key<'id, TsTypeAssertion> {
    #[inline(always)]
    pub fn type_annotation(self, ast: &Ast<'_, 'id>) -> Key<'id, TsType> {
        Key::new(self.raw.type_annotation(&ast.inner))
    }
    #[inline(always)]
    pub fn expression(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.expression(&ast.inner))
    }
    #[inline(always)]
    pub fn set_type_annotation(self, ast: &mut Ast<'_, 'id>, type_annotation: Key<'id, TsType>) {
        self.raw
            .set_type_annotation(&mut ast.inner, (type_annotation).raw);
    }
    #[inline(always)]
    pub fn set_expression(self, ast: &mut Ast<'_, 'id>, expression: Key<'id, Expr>) {
        self.raw.set_expression(&mut ast.inner, (expression).raw);
    }
}
impl<'id> Key<'id, TsNonNullExpression> {
    #[inline(always)]
    pub fn expression(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.expression(&ast.inner))
    }
    #[inline(always)]
    pub fn set_expression(self, ast: &mut Ast<'_, 'id>, expression: Key<'id, Expr>) {
        self.raw.set_expression(&mut ast.inner, (expression).raw);
    }
}
impl<'id> Key<'id, TsInstantiationExpression> {
    #[inline(always)]
    pub fn expression(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.expression(&ast.inner))
    }
    #[inline(always)]
    pub fn type_arguments(self, ast: &Ast<'_, 'id>) -> Key<'id, TsTypeParameterInstantiation> {
        Key::new(self.raw.type_arguments(&ast.inner))
    }
    #[inline(always)]
    pub fn set_expression(self, ast: &mut Ast<'_, 'id>, expression: Key<'id, Expr>) {
        self.raw.set_expression(&mut ast.inner, (expression).raw);
    }
    #[inline(always)]
    pub fn set_type_arguments(
        self,
        ast: &mut Ast<'_, 'id>,
        type_arguments: Key<'id, TsTypeParameterInstantiation>,
    ) {
        self.raw
            .set_type_arguments(&mut ast.inner, (type_arguments).raw);
    }
}
impl<'id> Key<'id, TsExportAssignment> {
    #[inline(always)]
    pub fn expression(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.expression(&ast.inner))
    }
    #[inline(always)]
    pub fn set_expression(self, ast: &mut Ast<'_, 'id>, expression: Key<'id, Expr>) {
        self.raw.set_expression(&mut ast.inner, (expression).raw);
    }
}
impl<'id> Key<'id, TsNamespaceExportDeclaration> {
    #[inline(always)]
    pub fn id(self, ast: &Ast<'_, 'id>) -> Key<'id, IdentifierName> {
        Key::new(self.raw.id(&ast.inner))
    }
    #[inline(always)]
    pub fn set_id(self, ast: &mut Ast<'_, 'id>, id: Key<'id, IdentifierName>) {
        self.raw.set_id(&mut ast.inner, (id).raw);
    }
}
impl<'id> Key<'id, TsImportEqualsDeclaration> {
    #[inline(always)]
    pub fn id(self, ast: &Ast<'_, 'id>) -> Key<'id, BindingIdentifier> {
        Key::new(self.raw.id(&ast.inner))
    }
    #[inline(always)]
    pub fn module_reference(self, ast: &Ast<'_, 'id>) -> Key<'id, TsModuleReference> {
        Key::new(self.raw.module_reference(&ast.inner))
    }
    #[inline(always)]
    pub fn import_kind(self, ast: &Ast<'_, 'id>) -> ImportOrExportKind {
        self.raw.import_kind(&ast.inner)
    }
    #[inline(always)]
    pub fn set_id(self, ast: &mut Ast<'_, 'id>, id: Key<'id, BindingIdentifier>) {
        self.raw.set_id(&mut ast.inner, (id).raw);
    }
    #[inline(always)]
    pub fn set_module_reference(
        self,
        ast: &mut Ast<'_, 'id>,
        module_reference: Key<'id, TsModuleReference>,
    ) {
        self.raw
            .set_module_reference(&mut ast.inner, (module_reference).raw);
    }
    #[inline(always)]
    pub fn set_import_kind(self, ast: &mut Ast<'_, 'id>, import_kind: ImportOrExportKind) {
        self.raw.set_import_kind(&mut ast.inner, import_kind);
    }
}
impl<'id> Key<'id, TsExternalModuleReference> {
    #[inline(always)]
    pub fn expression(self, ast: &Ast<'_, 'id>) -> Key<'id, StringLiteral> {
        Key::new(self.raw.expression(&ast.inner))
    }
    #[inline(always)]
    pub fn set_expression(self, ast: &mut Ast<'_, 'id>, expression: Key<'id, StringLiteral>) {
        self.raw.set_expression(&mut ast.inner, (expression).raw);
    }
}
impl<'id> Key<'id, TsIndexSignatureParameter> {
    #[inline(always)]
    pub fn name(self, ast: &Ast<'_, 'id>) -> Key<'id, BindingIdentifier> {
        Key::new(self.raw.name(&ast.inner))
    }
    #[inline(always)]
    pub fn type_annotation(self, ast: &Ast<'_, 'id>) -> Key<'id, TsTypeAnnotation> {
        Key::new(self.raw.type_annotation(&ast.inner))
    }
    #[inline(always)]
    pub fn set_name(self, ast: &mut Ast<'_, 'id>, name: Key<'id, BindingIdentifier>) {
        self.raw.set_name(&mut ast.inner, (name).raw);
    }
    #[inline(always)]
    pub fn set_type_annotation(
        self,
        ast: &mut Ast<'_, 'id>,
        type_annotation: Key<'id, TsTypeAnnotation>,
    ) {
        self.raw
            .set_type_annotation(&mut ast.inner, (type_annotation).raw);
    }
}
impl<'id> Key<'id, JsxElementName> {
    #[inline(always)]
    pub fn is_jsx_identifier(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_jsx_identifier(&ast.inner)
    }
    #[inline(always)]
    pub fn is_jsx_namespaced_name(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_jsx_namespaced_name(&ast.inner)
    }
    #[inline(always)]
    pub fn is_jsx_member_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_jsx_member_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn as_jsx_identifier(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, JsxIdentifier>> {
        self.raw.as_jsx_identifier(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_jsx_namespaced_name(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, JsxNamespacedName>> {
        self.raw.as_jsx_namespaced_name(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_jsx_member_expression(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, JsxMemberExpression>> {
        self.raw.as_jsx_member_expression(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, JsxMemberExpressionObject> {
    #[inline(always)]
    pub fn is_jsx_identifier(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_jsx_identifier(&ast.inner)
    }
    #[inline(always)]
    pub fn is_jsx_member_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_jsx_member_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn as_jsx_identifier(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, JsxIdentifier>> {
        self.raw.as_jsx_identifier(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_jsx_member_expression(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, JsxMemberExpression>> {
        self.raw.as_jsx_member_expression(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, JsxAttributeName> {
    #[inline(always)]
    pub fn is_jsx_identifier(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_jsx_identifier(&ast.inner)
    }
    #[inline(always)]
    pub fn is_jsx_namespaced_name(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_jsx_namespaced_name(&ast.inner)
    }
    #[inline(always)]
    pub fn as_jsx_identifier(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, JsxIdentifier>> {
        self.raw.as_jsx_identifier(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_jsx_namespaced_name(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, JsxNamespacedName>> {
        self.raw.as_jsx_namespaced_name(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, JsxAttributeItem> {
    #[inline(always)]
    pub fn is_jsx_attribute(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_jsx_attribute(&ast.inner)
    }
    #[inline(always)]
    pub fn is_jsx_spread_attribute(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_jsx_spread_attribute(&ast.inner)
    }
    #[inline(always)]
    pub fn as_jsx_attribute(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, JsxAttribute>> {
        self.raw.as_jsx_attribute(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_jsx_spread_attribute(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, JsxSpreadAttribute>> {
        self.raw.as_jsx_spread_attribute(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, JsxAttributeValue> {
    #[inline(always)]
    pub fn is_string_literal(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_string_literal(&ast.inner)
    }
    #[inline(always)]
    pub fn is_jsx_expression_container(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_jsx_expression_container(&ast.inner)
    }
    #[inline(always)]
    pub fn is_jsx_element(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_jsx_element(&ast.inner)
    }
    #[inline(always)]
    pub fn is_jsx_fragment(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_jsx_fragment(&ast.inner)
    }
    #[inline(always)]
    pub fn as_string_literal(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, StringLiteral>> {
        self.raw.as_string_literal(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_jsx_expression_container(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, JsxExpressionContainer>> {
        self.raw
            .as_jsx_expression_container(&ast.inner)
            .map(Key::new)
    }
    #[inline(always)]
    pub fn as_jsx_element(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, JsxElement>> {
        self.raw.as_jsx_element(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_jsx_fragment(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, JsxFragment>> {
        self.raw.as_jsx_fragment(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, JsxExpression> {
    #[inline(always)]
    pub fn is_expr(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_expr(&ast.inner)
    }
    #[inline(always)]
    pub fn is_jsx_empty_expression(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_jsx_empty_expression(&ast.inner)
    }
    #[inline(always)]
    pub fn as_expr(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, Expr>> {
        self.raw.as_expr(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_jsx_empty_expression(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, JsxEmptyExpression>> {
        self.raw.as_jsx_empty_expression(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, JsxChild> {
    #[inline(always)]
    pub fn is_jsx_text(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_jsx_text(&ast.inner)
    }
    #[inline(always)]
    pub fn is_jsx_expression_container(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_jsx_expression_container(&ast.inner)
    }
    #[inline(always)]
    pub fn is_jsx_spread_child(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_jsx_spread_child(&ast.inner)
    }
    #[inline(always)]
    pub fn is_jsx_element(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_jsx_element(&ast.inner)
    }
    #[inline(always)]
    pub fn is_jsx_fragment(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.is_jsx_fragment(&ast.inner)
    }
    #[inline(always)]
    pub fn as_jsx_text(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, JsxText>> {
        self.raw.as_jsx_text(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_jsx_expression_container(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, JsxExpressionContainer>> {
        self.raw
            .as_jsx_expression_container(&ast.inner)
            .map(Key::new)
    }
    #[inline(always)]
    pub fn as_jsx_spread_child(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, JsxSpreadChild>> {
        self.raw.as_jsx_spread_child(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_jsx_element(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, JsxElement>> {
        self.raw.as_jsx_element(&ast.inner).map(Key::new)
    }
    #[inline(always)]
    pub fn as_jsx_fragment(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, JsxFragment>> {
        self.raw.as_jsx_fragment(&ast.inner).map(Key::new)
    }
}
impl<'id> Key<'id, JsxElement> {
    #[inline(always)]
    pub fn opening_element(self, ast: &Ast<'_, 'id>) -> Key<'id, JsxOpeningElement> {
        Key::new(self.raw.opening_element(&ast.inner))
    }
    #[inline(always)]
    pub fn children(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<JsxChild>> {
        Key::new(self.raw.children(&ast.inner))
    }
    #[inline(always)]
    pub fn closing_element(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, JsxClosingElement>> {
        (self.raw.closing_element(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn set_opening_element(
        self,
        ast: &mut Ast<'_, 'id>,
        opening_element: Key<'id, JsxOpeningElement>,
    ) {
        self.raw
            .set_opening_element(&mut ast.inner, (opening_element).raw);
    }
    #[inline(always)]
    pub fn set_children(self, ast: &mut Ast<'_, 'id>, children: Key<'id, SubRange<JsxChild>>) {
        self.raw.set_children(&mut ast.inner, (children).raw);
    }
    #[inline(always)]
    pub fn set_closing_element(
        self,
        ast: &mut Ast<'_, 'id>,
        closing_element: Option<Key<'id, JsxClosingElement>>,
    ) {
        self.raw
            .set_closing_element(&mut ast.inner, (closing_element).map(Key::into_raw));
    }
}
impl<'id> Key<'id, JsxOpeningElement> {
    #[inline(always)]
    pub fn name(self, ast: &Ast<'_, 'id>) -> Key<'id, JsxElementName> {
        Key::new(self.raw.name(&ast.inner))
    }
    #[inline(always)]
    pub fn type_arguments(
        self,
        ast: &Ast<'_, 'id>,
    ) -> Option<Key<'id, TsTypeParameterInstantiation>> {
        (self.raw.type_arguments(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn attributes(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<JsxAttributeItem>> {
        Key::new(self.raw.attributes(&ast.inner))
    }
    #[inline(always)]
    pub fn self_closing(self, ast: &Ast<'_, 'id>) -> bool {
        self.raw.self_closing(&ast.inner)
    }
    #[inline(always)]
    pub fn set_name(self, ast: &mut Ast<'_, 'id>, name: Key<'id, JsxElementName>) {
        self.raw.set_name(&mut ast.inner, (name).raw);
    }
    #[inline(always)]
    pub fn set_type_arguments(
        self,
        ast: &mut Ast<'_, 'id>,
        type_arguments: Option<Key<'id, TsTypeParameterInstantiation>>,
    ) {
        self.raw
            .set_type_arguments(&mut ast.inner, (type_arguments).map(Key::into_raw));
    }
    #[inline(always)]
    pub fn set_attributes(
        self,
        ast: &mut Ast<'_, 'id>,
        attributes: Key<'id, SubRange<JsxAttributeItem>>,
    ) {
        self.raw.set_attributes(&mut ast.inner, (attributes).raw);
    }
    #[inline(always)]
    pub fn set_self_closing(self, ast: &mut Ast<'_, 'id>, self_closing: bool) {
        self.raw.set_self_closing(&mut ast.inner, self_closing);
    }
}
impl<'id> Key<'id, JsxClosingElement> {
    #[inline(always)]
    pub fn name(self, ast: &Ast<'_, 'id>) -> Key<'id, JsxElementName> {
        Key::new(self.raw.name(&ast.inner))
    }
    #[inline(always)]
    pub fn set_name(self, ast: &mut Ast<'_, 'id>, name: Key<'id, JsxElementName>) {
        self.raw.set_name(&mut ast.inner, (name).raw);
    }
}
impl<'id> Key<'id, JsxFragment> {
    #[inline(always)]
    pub fn opening_fragment(self, ast: &Ast<'_, 'id>) -> Key<'id, JsxOpeningFragment> {
        Key::new(self.raw.opening_fragment(&ast.inner))
    }
    #[inline(always)]
    pub fn children(self, ast: &Ast<'_, 'id>) -> Key<'id, SubRange<JsxChild>> {
        Key::new(self.raw.children(&ast.inner))
    }
    #[inline(always)]
    pub fn closing_fragment(self, ast: &Ast<'_, 'id>) -> Key<'id, JsxClosingFragment> {
        Key::new(self.raw.closing_fragment(&ast.inner))
    }
    #[inline(always)]
    pub fn set_opening_fragment(
        self,
        ast: &mut Ast<'_, 'id>,
        opening_fragment: Key<'id, JsxOpeningFragment>,
    ) {
        self.raw
            .set_opening_fragment(&mut ast.inner, (opening_fragment).raw);
    }
    #[inline(always)]
    pub fn set_children(self, ast: &mut Ast<'_, 'id>, children: Key<'id, SubRange<JsxChild>>) {
        self.raw.set_children(&mut ast.inner, (children).raw);
    }
    #[inline(always)]
    pub fn set_closing_fragment(
        self,
        ast: &mut Ast<'_, 'id>,
        closing_fragment: Key<'id, JsxClosingFragment>,
    ) {
        self.raw
            .set_closing_fragment(&mut ast.inner, (closing_fragment).raw);
    }
}
impl<'id> Key<'id, JsxOpeningFragment> {}
impl<'id> Key<'id, JsxClosingFragment> {}
impl<'id> Key<'id, JsxIdentifier> {
    #[inline(always)]
    pub fn name(self, ast: &Ast<'_, 'id>) -> Key<'id, AstUtf8> {
        Key::new(self.raw.name(&ast.inner))
    }
    #[inline(always)]
    pub fn set_name(self, ast: &mut Ast<'_, 'id>, name: Key<'id, AstUtf8>) {
        self.raw.set_name(&mut ast.inner, (name).raw);
    }
}
impl<'id> Key<'id, JsxNamespacedName> {
    #[inline(always)]
    pub fn namespace(self, ast: &Ast<'_, 'id>) -> Key<'id, JsxIdentifier> {
        Key::new(self.raw.namespace(&ast.inner))
    }
    #[inline(always)]
    pub fn name(self, ast: &Ast<'_, 'id>) -> Key<'id, JsxIdentifier> {
        Key::new(self.raw.name(&ast.inner))
    }
    #[inline(always)]
    pub fn set_namespace(self, ast: &mut Ast<'_, 'id>, namespace: Key<'id, JsxIdentifier>) {
        self.raw.set_namespace(&mut ast.inner, (namespace).raw);
    }
    #[inline(always)]
    pub fn set_name(self, ast: &mut Ast<'_, 'id>, name: Key<'id, JsxIdentifier>) {
        self.raw.set_name(&mut ast.inner, (name).raw);
    }
}
impl<'id> Key<'id, JsxMemberExpression> {
    #[inline(always)]
    pub fn object(self, ast: &Ast<'_, 'id>) -> Key<'id, JsxMemberExpressionObject> {
        Key::new(self.raw.object(&ast.inner))
    }
    #[inline(always)]
    pub fn property(self, ast: &Ast<'_, 'id>) -> Key<'id, JsxIdentifier> {
        Key::new(self.raw.property(&ast.inner))
    }
    #[inline(always)]
    pub fn set_object(self, ast: &mut Ast<'_, 'id>, object: Key<'id, JsxMemberExpressionObject>) {
        self.raw.set_object(&mut ast.inner, (object).raw);
    }
    #[inline(always)]
    pub fn set_property(self, ast: &mut Ast<'_, 'id>, property: Key<'id, JsxIdentifier>) {
        self.raw.set_property(&mut ast.inner, (property).raw);
    }
}
impl<'id> Key<'id, JsxAttribute> {
    #[inline(always)]
    pub fn name(self, ast: &Ast<'_, 'id>) -> Key<'id, JsxAttributeName> {
        Key::new(self.raw.name(&ast.inner))
    }
    #[inline(always)]
    pub fn value(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, JsxAttributeValue>> {
        (self.raw.value(&ast.inner)).map(Key::new)
    }
    #[inline(always)]
    pub fn set_name(self, ast: &mut Ast<'_, 'id>, name: Key<'id, JsxAttributeName>) {
        self.raw.set_name(&mut ast.inner, (name).raw);
    }
    #[inline(always)]
    pub fn set_value(self, ast: &mut Ast<'_, 'id>, value: Option<Key<'id, JsxAttributeValue>>) {
        self.raw
            .set_value(&mut ast.inner, (value).map(Key::into_raw));
    }
}
impl<'id> Key<'id, JsxSpreadAttribute> {
    #[inline(always)]
    pub fn argument(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.argument(&ast.inner))
    }
    #[inline(always)]
    pub fn set_argument(self, ast: &mut Ast<'_, 'id>, argument: Key<'id, Expr>) {
        self.raw.set_argument(&mut ast.inner, (argument).raw);
    }
}
impl<'id> Key<'id, JsxExpressionContainer> {
    #[inline(always)]
    pub fn expression(self, ast: &Ast<'_, 'id>) -> Key<'id, JsxExpression> {
        Key::new(self.raw.expression(&ast.inner))
    }
    #[inline(always)]
    pub fn set_expression(self, ast: &mut Ast<'_, 'id>, expression: Key<'id, JsxExpression>) {
        self.raw.set_expression(&mut ast.inner, (expression).raw);
    }
}
impl<'id> Key<'id, JsxEmptyExpression> {}
impl<'id> Key<'id, JsxText> {
    #[inline(always)]
    pub fn value(self, ast: &Ast<'_, 'id>) -> Key<'id, AstUtf8> {
        Key::new(self.raw.value(&ast.inner))
    }
    #[inline(always)]
    pub fn set_value(self, ast: &mut Ast<'_, 'id>, value: Key<'id, AstUtf8>) {
        self.raw.set_value(&mut ast.inner, (value).raw);
    }
}
impl<'id> Key<'id, JsxSpreadChild> {
    #[inline(always)]
    pub fn expression(self, ast: &Ast<'_, 'id>) -> Key<'id, Expr> {
        Key::new(self.raw.expression(&ast.inner))
    }
    #[inline(always)]
    pub fn set_expression(self, ast: &mut Ast<'_, 'id>, expression: Key<'id, Expr>) {
        self.raw.set_expression(&mut ast.inner, (expression).raw);
    }
}
