#![allow(unused, clippy::useless_conversion, clippy::single_match)]
use crate::safe::{Key, TraverseCtx, TraverseMutCtx, traverse_mut_slot};
use crate::visit::WalkMut;
use crate::*;
/// Hooks invoked before and after each concrete node, with immutable branded AST access.
pub trait Traverse<'a, 'id, State = ()> {
    /// Whether traversal enters pure TypeScript type subtrees.
    const VISIT_TS_TYPES: bool = true;
    #[inline]
    fn enter_node(&mut self, node_id: Key<'id, NodeId>, ctx: &mut TraverseCtx<'_, 'a, 'id, State>) {
    }
    #[inline]
    fn exit_node(&mut self, node_id: Key<'id, NodeId>, ctx: &mut TraverseCtx<'_, 'a, 'id, State>) {}
    #[inline]
    fn enter_program(
        &mut self,
        node: Key<'id, Program>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_program(&mut self, node: Key<'id, Program>, ctx: &mut TraverseCtx<'_, 'a, 'id, State>) {
    }
    #[inline]
    fn enter_stmt(&mut self, node: Key<'id, Stmt>, ctx: &mut TraverseCtx<'_, 'a, 'id, State>) {}
    #[inline]
    fn exit_stmt(&mut self, node: Key<'id, Stmt>, ctx: &mut TraverseCtx<'_, 'a, 'id, State>) {}
    #[inline]
    fn enter_decl(&mut self, node: Key<'id, Decl>, ctx: &mut TraverseCtx<'_, 'a, 'id, State>) {}
    #[inline]
    fn exit_decl(&mut self, node: Key<'id, Decl>, ctx: &mut TraverseCtx<'_, 'a, 'id, State>) {}
    #[inline]
    fn enter_expr(&mut self, node: Key<'id, Expr>, ctx: &mut TraverseCtx<'_, 'a, 'id, State>) {}
    #[inline]
    fn exit_expr(&mut self, node: Key<'id, Expr>, ctx: &mut TraverseCtx<'_, 'a, 'id, State>) {}
    #[inline]
    fn enter_binding_pattern(
        &mut self,
        node: Key<'id, BindingPattern>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_binding_pattern(
        &mut self,
        node: Key<'id, BindingPattern>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_assignment_target(
        &mut self,
        node: Key<'id, AssignmentTarget>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_assignment_target(
        &mut self,
        node: Key<'id, AssignmentTarget>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_simple_assignment_target(
        &mut self,
        node: Key<'id, SimpleAssignmentTarget>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_simple_assignment_target(
        &mut self,
        node: Key<'id, SimpleAssignmentTarget>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_property_key(
        &mut self,
        node: Key<'id, PropertyKey>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_property_key(
        &mut self,
        node: Key<'id, PropertyKey>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_module_export_name(
        &mut self,
        node: Key<'id, ModuleExportName>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_module_export_name(
        &mut self,
        node: Key<'id, ModuleExportName>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_argument(
        &mut self,
        node: Key<'id, Argument>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_argument(
        &mut self,
        node: Key<'id, Argument>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_object_property_kind(
        &mut self,
        node: Key<'id, ObjectPropertyKind>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_object_property_kind(
        &mut self,
        node: Key<'id, ObjectPropertyKind>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_for_statement_init(
        &mut self,
        node: Key<'id, ForStatementInit>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_for_statement_init(
        &mut self,
        node: Key<'id, ForStatementInit>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_for_statement_left(
        &mut self,
        node: Key<'id, ForStatementLeft>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_for_statement_left(
        &mut self,
        node: Key<'id, ForStatementLeft>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_arrow_function_body(
        &mut self,
        node: Key<'id, ArrowFunctionBody>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_arrow_function_body(
        &mut self,
        node: Key<'id, ArrowFunctionBody>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_formal_parameter_item(
        &mut self,
        node: Key<'id, FormalParameterItem>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_formal_parameter_item(
        &mut self,
        node: Key<'id, FormalParameterItem>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_formal_parameter_pattern(
        &mut self,
        node: Key<'id, FormalParameterPattern>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_formal_parameter_pattern(
        &mut self,
        node: Key<'id, FormalParameterPattern>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_class_element(
        &mut self,
        node: Key<'id, ClassElement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_class_element(
        &mut self,
        node: Key<'id, ClassElement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_import_declaration_specifier(
        &mut self,
        node: Key<'id, ImportDeclarationSpecifier>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_import_declaration_specifier(
        &mut self,
        node: Key<'id, ImportDeclarationSpecifier>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_export_default_declaration_kind(
        &mut self,
        node: Key<'id, ExportDefaultDeclarationKind>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_export_default_declaration_kind(
        &mut self,
        node: Key<'id, ExportDefaultDeclarationKind>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_super(&mut self, node: Key<'id, Super>, ctx: &mut TraverseCtx<'_, 'a, 'id, State>) {}
    #[inline]
    fn exit_super(&mut self, node: Key<'id, Super>, ctx: &mut TraverseCtx<'_, 'a, 'id, State>) {}
    #[inline]
    fn enter_this_expression(
        &mut self,
        node: Key<'id, ThisExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_this_expression(
        &mut self,
        node: Key<'id, ThisExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_string_literal(
        &mut self,
        node: Key<'id, StringLiteral>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_string_literal(
        &mut self,
        node: Key<'id, StringLiteral>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_numeric_literal(
        &mut self,
        node: Key<'id, NumericLiteral>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_numeric_literal(
        &mut self,
        node: Key<'id, NumericLiteral>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_big_int_literal(
        &mut self,
        node: Key<'id, BigIntLiteral>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_big_int_literal(
        &mut self,
        node: Key<'id, BigIntLiteral>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_boolean_literal(
        &mut self,
        node: Key<'id, BooleanLiteral>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_boolean_literal(
        &mut self,
        node: Key<'id, BooleanLiteral>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_null_literal(
        &mut self,
        node: Key<'id, NullLiteral>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_null_literal(
        &mut self,
        node: Key<'id, NullLiteral>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_reg_exp_literal(
        &mut self,
        node: Key<'id, RegExpLiteral>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_reg_exp_literal(
        &mut self,
        node: Key<'id, RegExpLiteral>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_template_literal(
        &mut self,
        node: Key<'id, TemplateLiteral>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_template_literal(
        &mut self,
        node: Key<'id, TemplateLiteral>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_template_element(
        &mut self,
        node: Key<'id, TemplateElement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_template_element(
        &mut self,
        node: Key<'id, TemplateElement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_identifier_reference(
        &mut self,
        node: Key<'id, IdentifierReference>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_identifier_reference(
        &mut self,
        node: Key<'id, IdentifierReference>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_private_identifier(
        &mut self,
        node: Key<'id, PrivateIdentifier>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_private_identifier(
        &mut self,
        node: Key<'id, PrivateIdentifier>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_binding_identifier(
        &mut self,
        node: Key<'id, BindingIdentifier>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_binding_identifier(
        &mut self,
        node: Key<'id, BindingIdentifier>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_identifier_name(
        &mut self,
        node: Key<'id, IdentifierName>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_identifier_name(
        &mut self,
        node: Key<'id, IdentifierName>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_label_identifier(
        &mut self,
        node: Key<'id, LabelIdentifier>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_label_identifier(
        &mut self,
        node: Key<'id, LabelIdentifier>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_assignment_pattern(
        &mut self,
        node: Key<'id, AssignmentPattern>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_assignment_pattern(
        &mut self,
        node: Key<'id, AssignmentPattern>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_binding_rest_element(
        &mut self,
        node: Key<'id, BindingRestElement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_binding_rest_element(
        &mut self,
        node: Key<'id, BindingRestElement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_array_pattern(
        &mut self,
        node: Key<'id, ArrayPattern>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_array_pattern(
        &mut self,
        node: Key<'id, ArrayPattern>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_object_pattern(
        &mut self,
        node: Key<'id, ObjectPattern>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_object_pattern(
        &mut self,
        node: Key<'id, ObjectPattern>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_binding_property(
        &mut self,
        node: Key<'id, BindingProperty>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_binding_property(
        &mut self,
        node: Key<'id, BindingProperty>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_binary_expression(
        &mut self,
        node: Key<'id, BinaryExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_binary_expression(
        &mut self,
        node: Key<'id, BinaryExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_logical_expression(
        &mut self,
        node: Key<'id, LogicalExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_logical_expression(
        &mut self,
        node: Key<'id, LogicalExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_conditional_expression(
        &mut self,
        node: Key<'id, ConditionalExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_conditional_expression(
        &mut self,
        node: Key<'id, ConditionalExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_unary_expression(
        &mut self,
        node: Key<'id, UnaryExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_unary_expression(
        &mut self,
        node: Key<'id, UnaryExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_update_expression(
        &mut self,
        node: Key<'id, UpdateExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_update_expression(
        &mut self,
        node: Key<'id, UpdateExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_assignment_expression(
        &mut self,
        node: Key<'id, AssignmentExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_assignment_expression(
        &mut self,
        node: Key<'id, AssignmentExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_variable_declaration(
        &mut self,
        node: Key<'id, VariableDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_variable_declaration(
        &mut self,
        node: Key<'id, VariableDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_variable_declarator(
        &mut self,
        node: Key<'id, VariableDeclarator>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_variable_declarator(
        &mut self,
        node: Key<'id, VariableDeclarator>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_if_statement(
        &mut self,
        node: Key<'id, IfStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_if_statement(
        &mut self,
        node: Key<'id, IfStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_switch_statement(
        &mut self,
        node: Key<'id, SwitchStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_switch_statement(
        &mut self,
        node: Key<'id, SwitchStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_switch_case(
        &mut self,
        node: Key<'id, SwitchCase>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_switch_case(
        &mut self,
        node: Key<'id, SwitchCase>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_for_statement(
        &mut self,
        node: Key<'id, ForStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_for_statement(
        &mut self,
        node: Key<'id, ForStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_for_in_statement(
        &mut self,
        node: Key<'id, ForInStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_for_in_statement(
        &mut self,
        node: Key<'id, ForInStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_for_of_statement(
        &mut self,
        node: Key<'id, ForOfStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_for_of_statement(
        &mut self,
        node: Key<'id, ForOfStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_try_statement(
        &mut self,
        node: Key<'id, TryStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_try_statement(
        &mut self,
        node: Key<'id, TryStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_catch_clause(
        &mut self,
        node: Key<'id, CatchClause>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_catch_clause(
        &mut self,
        node: Key<'id, CatchClause>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_break_statement(
        &mut self,
        node: Key<'id, BreakStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_break_statement(
        &mut self,
        node: Key<'id, BreakStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_continue_statement(
        &mut self,
        node: Key<'id, ContinueStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_continue_statement(
        &mut self,
        node: Key<'id, ContinueStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_labeled_statement(
        &mut self,
        node: Key<'id, LabeledStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_labeled_statement(
        &mut self,
        node: Key<'id, LabeledStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_expression_statement(
        &mut self,
        node: Key<'id, ExpressionStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_expression_statement(
        &mut self,
        node: Key<'id, ExpressionStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_return_statement(
        &mut self,
        node: Key<'id, ReturnStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_return_statement(
        &mut self,
        node: Key<'id, ReturnStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_throw_statement(
        &mut self,
        node: Key<'id, ThrowStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_throw_statement(
        &mut self,
        node: Key<'id, ThrowStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_debugger_statement(
        &mut self,
        node: Key<'id, DebuggerStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_debugger_statement(
        &mut self,
        node: Key<'id, DebuggerStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_empty_statement(
        &mut self,
        node: Key<'id, EmptyStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_empty_statement(
        &mut self,
        node: Key<'id, EmptyStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_directive(
        &mut self,
        node: Key<'id, Directive>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_directive(
        &mut self,
        node: Key<'id, Directive>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_decorator(
        &mut self,
        node: Key<'id, Decorator>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_decorator(
        &mut self,
        node: Key<'id, Decorator>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_class(&mut self, node: Key<'id, Class>, ctx: &mut TraverseCtx<'_, 'a, 'id, State>) {}
    #[inline]
    fn exit_class(&mut self, node: Key<'id, Class>, ctx: &mut TraverseCtx<'_, 'a, 'id, State>) {}
    #[inline]
    fn enter_class_body(
        &mut self,
        node: Key<'id, ClassBody>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_class_body(
        &mut self,
        node: Key<'id, ClassBody>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_method_definition(
        &mut self,
        node: Key<'id, MethodDefinition>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_method_definition(
        &mut self,
        node: Key<'id, MethodDefinition>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_property_definition(
        &mut self,
        node: Key<'id, PropertyDefinition>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_property_definition(
        &mut self,
        node: Key<'id, PropertyDefinition>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_static_block(
        &mut self,
        node: Key<'id, StaticBlock>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_static_block(
        &mut self,
        node: Key<'id, StaticBlock>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_function(
        &mut self,
        node: Key<'id, Function>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_function(
        &mut self,
        node: Key<'id, Function>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_function_body(
        &mut self,
        node: Key<'id, FunctionBody>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_function_body(
        &mut self,
        node: Key<'id, FunctionBody>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_block_statement(
        &mut self,
        node: Key<'id, BlockStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_block_statement(
        &mut self,
        node: Key<'id, BlockStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_while_statement(
        &mut self,
        node: Key<'id, WhileStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_while_statement(
        &mut self,
        node: Key<'id, WhileStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_do_while_statement(
        &mut self,
        node: Key<'id, DoWhileStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_do_while_statement(
        &mut self,
        node: Key<'id, DoWhileStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_with_statement(
        &mut self,
        node: Key<'id, WithStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_with_statement(
        &mut self,
        node: Key<'id, WithStatement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_formal_parameters(
        &mut self,
        node: Key<'id, FormalParameters>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_formal_parameters(
        &mut self,
        node: Key<'id, FormalParameters>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_formal_parameter(
        &mut self,
        node: Key<'id, FormalParameter>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_formal_parameter(
        &mut self,
        node: Key<'id, FormalParameter>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_formal_parameter_rest(
        &mut self,
        node: Key<'id, FormalParameterRest>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_formal_parameter_rest(
        &mut self,
        node: Key<'id, FormalParameterRest>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_array_expression(
        &mut self,
        node: Key<'id, ArrayExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_array_expression(
        &mut self,
        node: Key<'id, ArrayExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_object_expression(
        &mut self,
        node: Key<'id, ObjectExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_object_expression(
        &mut self,
        node: Key<'id, ObjectExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_spread_element(
        &mut self,
        node: Key<'id, SpreadElement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_spread_element(
        &mut self,
        node: Key<'id, SpreadElement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_object_property(
        &mut self,
        node: Key<'id, ObjectProperty>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_object_property(
        &mut self,
        node: Key<'id, ObjectProperty>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_parenthesized_expression(
        &mut self,
        node: Key<'id, ParenthesizedExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_parenthesized_expression(
        &mut self,
        node: Key<'id, ParenthesizedExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_arrow_function_expression(
        &mut self,
        node: Key<'id, ArrowFunctionExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_arrow_function_expression(
        &mut self,
        node: Key<'id, ArrowFunctionExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_sequence_expression(
        &mut self,
        node: Key<'id, SequenceExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_sequence_expression(
        &mut self,
        node: Key<'id, SequenceExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_member_expression(
        &mut self,
        node: Key<'id, MemberExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_member_expression(
        &mut self,
        node: Key<'id, MemberExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_call_expression(
        &mut self,
        node: Key<'id, CallExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_call_expression(
        &mut self,
        node: Key<'id, CallExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_chain_expression(
        &mut self,
        node: Key<'id, ChainExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_chain_expression(
        &mut self,
        node: Key<'id, ChainExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_tagged_template_expression(
        &mut self,
        node: Key<'id, TaggedTemplateExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_tagged_template_expression(
        &mut self,
        node: Key<'id, TaggedTemplateExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_new_expression(
        &mut self,
        node: Key<'id, NewExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_new_expression(
        &mut self,
        node: Key<'id, NewExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_await_expression(
        &mut self,
        node: Key<'id, AwaitExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_await_expression(
        &mut self,
        node: Key<'id, AwaitExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_yield_expression(
        &mut self,
        node: Key<'id, YieldExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_yield_expression(
        &mut self,
        node: Key<'id, YieldExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_meta_property(
        &mut self,
        node: Key<'id, MetaProperty>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_meta_property(
        &mut self,
        node: Key<'id, MetaProperty>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_import_expression(
        &mut self,
        node: Key<'id, ImportExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_import_expression(
        &mut self,
        node: Key<'id, ImportExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_import_declaration(
        &mut self,
        node: Key<'id, ImportDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_import_declaration(
        &mut self,
        node: Key<'id, ImportDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_import_specifier(
        &mut self,
        node: Key<'id, ImportSpecifier>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_import_specifier(
        &mut self,
        node: Key<'id, ImportSpecifier>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_import_default_specifier(
        &mut self,
        node: Key<'id, ImportDefaultSpecifier>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_import_default_specifier(
        &mut self,
        node: Key<'id, ImportDefaultSpecifier>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_import_namespace_specifier(
        &mut self,
        node: Key<'id, ImportNamespaceSpecifier>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_import_namespace_specifier(
        &mut self,
        node: Key<'id, ImportNamespaceSpecifier>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_import_attribute(
        &mut self,
        node: Key<'id, ImportAttribute>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_import_attribute(
        &mut self,
        node: Key<'id, ImportAttribute>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_export_named_declaration(
        &mut self,
        node: Key<'id, ExportNamedDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_export_named_declaration(
        &mut self,
        node: Key<'id, ExportNamedDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_export_default_declaration(
        &mut self,
        node: Key<'id, ExportDefaultDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_export_default_declaration(
        &mut self,
        node: Key<'id, ExportDefaultDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_export_all_declaration(
        &mut self,
        node: Key<'id, ExportAllDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_export_all_declaration(
        &mut self,
        node: Key<'id, ExportAllDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_export_specifier(
        &mut self,
        node: Key<'id, ExportSpecifier>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_export_specifier(
        &mut self,
        node: Key<'id, ExportSpecifier>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_hashbang(
        &mut self,
        node: Key<'id, Hashbang>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_hashbang(
        &mut self,
        node: Key<'id, Hashbang>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_type(&mut self, node: Key<'id, TsType>, ctx: &mut TraverseCtx<'_, 'a, 'id, State>) {
    }
    #[inline]
    fn exit_ts_type(&mut self, node: Key<'id, TsType>, ctx: &mut TraverseCtx<'_, 'a, 'id, State>) {}
    #[inline]
    fn enter_ts_type_name(
        &mut self,
        node: Key<'id, TsTypeName>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_type_name(
        &mut self,
        node: Key<'id, TsTypeName>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_qualified_name_left(
        &mut self,
        node: Key<'id, TsQualifiedNameLeft>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_qualified_name_left(
        &mut self,
        node: Key<'id, TsQualifiedNameLeft>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_import_type_qualifier(
        &mut self,
        node: Key<'id, TsImportTypeQualifier>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_import_type_qualifier(
        &mut self,
        node: Key<'id, TsImportTypeQualifier>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_type_query_expr_name(
        &mut self,
        node: Key<'id, TsTypeQueryExprName>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_type_query_expr_name(
        &mut self,
        node: Key<'id, TsTypeQueryExprName>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_literal(
        &mut self,
        node: Key<'id, TsLiteral>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_literal(
        &mut self,
        node: Key<'id, TsLiteral>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_tuple_element(
        &mut self,
        node: Key<'id, TsTupleElement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_tuple_element(
        &mut self,
        node: Key<'id, TsTupleElement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_type_element(
        &mut self,
        node: Key<'id, TsTypeElement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_type_element(
        &mut self,
        node: Key<'id, TsTypeElement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_type_predicate_name(
        &mut self,
        node: Key<'id, TsTypePredicateName>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_type_predicate_name(
        &mut self,
        node: Key<'id, TsTypePredicateName>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_enum_member_name(
        &mut self,
        node: Key<'id, TsEnumMemberName>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_enum_member_name(
        &mut self,
        node: Key<'id, TsEnumMemberName>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_module_name(
        &mut self,
        node: Key<'id, TsModuleName>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_module_name(
        &mut self,
        node: Key<'id, TsModuleName>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_module_body(
        &mut self,
        node: Key<'id, TsModuleBody>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_module_body(
        &mut self,
        node: Key<'id, TsModuleBody>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_module_reference(
        &mut self,
        node: Key<'id, TsModuleReference>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_module_reference(
        &mut self,
        node: Key<'id, TsModuleReference>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_function(
        &mut self,
        node: Key<'id, TsFunction>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_function(
        &mut self,
        node: Key<'id, TsFunction>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_method_definition(
        &mut self,
        node: Key<'id, TsMethodDefinition>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_method_definition(
        &mut self,
        node: Key<'id, TsMethodDefinition>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_type_annotation(
        &mut self,
        node: Key<'id, TsTypeAnnotation>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_type_annotation(
        &mut self,
        node: Key<'id, TsTypeAnnotation>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_any_keyword(
        &mut self,
        node: Key<'id, TsAnyKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_any_keyword(
        &mut self,
        node: Key<'id, TsAnyKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_unknown_keyword(
        &mut self,
        node: Key<'id, TsUnknownKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_unknown_keyword(
        &mut self,
        node: Key<'id, TsUnknownKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_never_keyword(
        &mut self,
        node: Key<'id, TsNeverKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_never_keyword(
        &mut self,
        node: Key<'id, TsNeverKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_void_keyword(
        &mut self,
        node: Key<'id, TsVoidKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_void_keyword(
        &mut self,
        node: Key<'id, TsVoidKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_null_keyword(
        &mut self,
        node: Key<'id, TsNullKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_null_keyword(
        &mut self,
        node: Key<'id, TsNullKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_undefined_keyword(
        &mut self,
        node: Key<'id, TsUndefinedKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_undefined_keyword(
        &mut self,
        node: Key<'id, TsUndefinedKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_string_keyword(
        &mut self,
        node: Key<'id, TsStringKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_string_keyword(
        &mut self,
        node: Key<'id, TsStringKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_number_keyword(
        &mut self,
        node: Key<'id, TsNumberKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_number_keyword(
        &mut self,
        node: Key<'id, TsNumberKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_big_int_keyword(
        &mut self,
        node: Key<'id, TsBigIntKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_big_int_keyword(
        &mut self,
        node: Key<'id, TsBigIntKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_boolean_keyword(
        &mut self,
        node: Key<'id, TsBooleanKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_boolean_keyword(
        &mut self,
        node: Key<'id, TsBooleanKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_symbol_keyword(
        &mut self,
        node: Key<'id, TsSymbolKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_symbol_keyword(
        &mut self,
        node: Key<'id, TsSymbolKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_object_keyword(
        &mut self,
        node: Key<'id, TsObjectKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_object_keyword(
        &mut self,
        node: Key<'id, TsObjectKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_intrinsic_keyword(
        &mut self,
        node: Key<'id, TsIntrinsicKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_intrinsic_keyword(
        &mut self,
        node: Key<'id, TsIntrinsicKeyword>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_this_type(
        &mut self,
        node: Key<'id, TsThisType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_this_type(
        &mut self,
        node: Key<'id, TsThisType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_type_reference(
        &mut self,
        node: Key<'id, TsTypeReference>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_type_reference(
        &mut self,
        node: Key<'id, TsTypeReference>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_qualified_name(
        &mut self,
        node: Key<'id, TsQualifiedName>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_qualified_name(
        &mut self,
        node: Key<'id, TsQualifiedName>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_type_query(
        &mut self,
        node: Key<'id, TsTypeQuery>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_type_query(
        &mut self,
        node: Key<'id, TsTypeQuery>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_import_type(
        &mut self,
        node: Key<'id, TsImportType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_import_type(
        &mut self,
        node: Key<'id, TsImportType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_type_parameter(
        &mut self,
        node: Key<'id, TsTypeParameter>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_type_parameter(
        &mut self,
        node: Key<'id, TsTypeParameter>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_type_parameter_declaration(
        &mut self,
        node: Key<'id, TsTypeParameterDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_type_parameter_declaration(
        &mut self,
        node: Key<'id, TsTypeParameterDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_type_parameter_instantiation(
        &mut self,
        node: Key<'id, TsTypeParameterInstantiation>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_type_parameter_instantiation(
        &mut self,
        node: Key<'id, TsTypeParameterInstantiation>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_literal_type(
        &mut self,
        node: Key<'id, TsLiteralType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_literal_type(
        &mut self,
        node: Key<'id, TsLiteralType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_template_literal_type(
        &mut self,
        node: Key<'id, TsTemplateLiteralType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_template_literal_type(
        &mut self,
        node: Key<'id, TsTemplateLiteralType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_array_type(
        &mut self,
        node: Key<'id, TsArrayType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_array_type(
        &mut self,
        node: Key<'id, TsArrayType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_indexed_access_type(
        &mut self,
        node: Key<'id, TsIndexedAccessType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_indexed_access_type(
        &mut self,
        node: Key<'id, TsIndexedAccessType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_tuple_type(
        &mut self,
        node: Key<'id, TsTupleType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_tuple_type(
        &mut self,
        node: Key<'id, TsTupleType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_named_tuple_member(
        &mut self,
        node: Key<'id, TsNamedTupleMember>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_named_tuple_member(
        &mut self,
        node: Key<'id, TsNamedTupleMember>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_optional_type(
        &mut self,
        node: Key<'id, TsOptionalType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_optional_type(
        &mut self,
        node: Key<'id, TsOptionalType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_rest_type(
        &mut self,
        node: Key<'id, TsRestType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_rest_type(
        &mut self,
        node: Key<'id, TsRestType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_js_doc_nullable_type(
        &mut self,
        node: Key<'id, TsJsDocNullableType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_js_doc_nullable_type(
        &mut self,
        node: Key<'id, TsJsDocNullableType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_js_doc_non_nullable_type(
        &mut self,
        node: Key<'id, TsJsDocNonNullableType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_js_doc_non_nullable_type(
        &mut self,
        node: Key<'id, TsJsDocNonNullableType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_js_doc_unknown_type(
        &mut self,
        node: Key<'id, TsJsDocUnknownType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_js_doc_unknown_type(
        &mut self,
        node: Key<'id, TsJsDocUnknownType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_union_type(
        &mut self,
        node: Key<'id, TsUnionType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_union_type(
        &mut self,
        node: Key<'id, TsUnionType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_intersection_type(
        &mut self,
        node: Key<'id, TsIntersectionType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_intersection_type(
        &mut self,
        node: Key<'id, TsIntersectionType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_conditional_type(
        &mut self,
        node: Key<'id, TsConditionalType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_conditional_type(
        &mut self,
        node: Key<'id, TsConditionalType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_infer_type(
        &mut self,
        node: Key<'id, TsInferType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_infer_type(
        &mut self,
        node: Key<'id, TsInferType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_type_operator(
        &mut self,
        node: Key<'id, TsTypeOperator>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_type_operator(
        &mut self,
        node: Key<'id, TsTypeOperator>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_parenthesized_type(
        &mut self,
        node: Key<'id, TsParenthesizedType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_parenthesized_type(
        &mut self,
        node: Key<'id, TsParenthesizedType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_function_type(
        &mut self,
        node: Key<'id, TsFunctionType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_function_type(
        &mut self,
        node: Key<'id, TsFunctionType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_constructor_type(
        &mut self,
        node: Key<'id, TsConstructorType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_constructor_type(
        &mut self,
        node: Key<'id, TsConstructorType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_type_predicate(
        &mut self,
        node: Key<'id, TsTypePredicate>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_type_predicate(
        &mut self,
        node: Key<'id, TsTypePredicate>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_type_literal(
        &mut self,
        node: Key<'id, TsTypeLiteral>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_type_literal(
        &mut self,
        node: Key<'id, TsTypeLiteral>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_mapped_type(
        &mut self,
        node: Key<'id, TsMappedType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_mapped_type(
        &mut self,
        node: Key<'id, TsMappedType>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_property_signature(
        &mut self,
        node: Key<'id, TsPropertySignature>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_property_signature(
        &mut self,
        node: Key<'id, TsPropertySignature>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_method_signature(
        &mut self,
        node: Key<'id, TsMethodSignature>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_method_signature(
        &mut self,
        node: Key<'id, TsMethodSignature>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_call_signature_declaration(
        &mut self,
        node: Key<'id, TsCallSignatureDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_call_signature_declaration(
        &mut self,
        node: Key<'id, TsCallSignatureDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_construct_signature_declaration(
        &mut self,
        node: Key<'id, TsConstructSignatureDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_construct_signature_declaration(
        &mut self,
        node: Key<'id, TsConstructSignatureDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_index_signature(
        &mut self,
        node: Key<'id, TsIndexSignature>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_index_signature(
        &mut self,
        node: Key<'id, TsIndexSignature>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_type_alias_declaration(
        &mut self,
        node: Key<'id, TsTypeAliasDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_type_alias_declaration(
        &mut self,
        node: Key<'id, TsTypeAliasDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_interface_declaration(
        &mut self,
        node: Key<'id, TsInterfaceDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_interface_declaration(
        &mut self,
        node: Key<'id, TsInterfaceDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_interface_body(
        &mut self,
        node: Key<'id, TsInterfaceBody>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_interface_body(
        &mut self,
        node: Key<'id, TsInterfaceBody>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_interface_heritage(
        &mut self,
        node: Key<'id, TsInterfaceHeritage>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_interface_heritage(
        &mut self,
        node: Key<'id, TsInterfaceHeritage>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_class_implements(
        &mut self,
        node: Key<'id, TsClassImplements>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_class_implements(
        &mut self,
        node: Key<'id, TsClassImplements>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_enum_declaration(
        &mut self,
        node: Key<'id, TsEnumDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_enum_declaration(
        &mut self,
        node: Key<'id, TsEnumDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_enum_body(
        &mut self,
        node: Key<'id, TsEnumBody>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_enum_body(
        &mut self,
        node: Key<'id, TsEnumBody>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_enum_member(
        &mut self,
        node: Key<'id, TsEnumMember>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_enum_member(
        &mut self,
        node: Key<'id, TsEnumMember>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_module_declaration(
        &mut self,
        node: Key<'id, TsModuleDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_module_declaration(
        &mut self,
        node: Key<'id, TsModuleDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_module_block(
        &mut self,
        node: Key<'id, TsModuleBlock>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_module_block(
        &mut self,
        node: Key<'id, TsModuleBlock>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_global_declaration(
        &mut self,
        node: Key<'id, TsGlobalDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_global_declaration(
        &mut self,
        node: Key<'id, TsGlobalDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_parameter_property(
        &mut self,
        node: Key<'id, TsParameterProperty>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_parameter_property(
        &mut self,
        node: Key<'id, TsParameterProperty>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_this_parameter(
        &mut self,
        node: Key<'id, TsThisParameter>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_this_parameter(
        &mut self,
        node: Key<'id, TsThisParameter>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_as_expression(
        &mut self,
        node: Key<'id, TsAsExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_as_expression(
        &mut self,
        node: Key<'id, TsAsExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_satisfies_expression(
        &mut self,
        node: Key<'id, TsSatisfiesExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_satisfies_expression(
        &mut self,
        node: Key<'id, TsSatisfiesExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_type_assertion(
        &mut self,
        node: Key<'id, TsTypeAssertion>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_type_assertion(
        &mut self,
        node: Key<'id, TsTypeAssertion>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_non_null_expression(
        &mut self,
        node: Key<'id, TsNonNullExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_non_null_expression(
        &mut self,
        node: Key<'id, TsNonNullExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_instantiation_expression(
        &mut self,
        node: Key<'id, TsInstantiationExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_instantiation_expression(
        &mut self,
        node: Key<'id, TsInstantiationExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_export_assignment(
        &mut self,
        node: Key<'id, TsExportAssignment>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_export_assignment(
        &mut self,
        node: Key<'id, TsExportAssignment>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_namespace_export_declaration(
        &mut self,
        node: Key<'id, TsNamespaceExportDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_namespace_export_declaration(
        &mut self,
        node: Key<'id, TsNamespaceExportDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_import_equals_declaration(
        &mut self,
        node: Key<'id, TsImportEqualsDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_import_equals_declaration(
        &mut self,
        node: Key<'id, TsImportEqualsDeclaration>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_external_module_reference(
        &mut self,
        node: Key<'id, TsExternalModuleReference>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_external_module_reference(
        &mut self,
        node: Key<'id, TsExternalModuleReference>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_ts_index_signature_parameter(
        &mut self,
        node: Key<'id, TsIndexSignatureParameter>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_ts_index_signature_parameter(
        &mut self,
        node: Key<'id, TsIndexSignatureParameter>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_jsx_element_name(
        &mut self,
        node: Key<'id, JsxElementName>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_jsx_element_name(
        &mut self,
        node: Key<'id, JsxElementName>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_jsx_member_expression_object(
        &mut self,
        node: Key<'id, JsxMemberExpressionObject>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_jsx_member_expression_object(
        &mut self,
        node: Key<'id, JsxMemberExpressionObject>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_jsx_attribute_name(
        &mut self,
        node: Key<'id, JsxAttributeName>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_jsx_attribute_name(
        &mut self,
        node: Key<'id, JsxAttributeName>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_jsx_attribute_item(
        &mut self,
        node: Key<'id, JsxAttributeItem>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_jsx_attribute_item(
        &mut self,
        node: Key<'id, JsxAttributeItem>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_jsx_attribute_value(
        &mut self,
        node: Key<'id, JsxAttributeValue>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_jsx_attribute_value(
        &mut self,
        node: Key<'id, JsxAttributeValue>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_jsx_expression(
        &mut self,
        node: Key<'id, JsxExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_jsx_expression(
        &mut self,
        node: Key<'id, JsxExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_jsx_child(
        &mut self,
        node: Key<'id, JsxChild>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_jsx_child(
        &mut self,
        node: Key<'id, JsxChild>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_jsx_element(
        &mut self,
        node: Key<'id, JsxElement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_jsx_element(
        &mut self,
        node: Key<'id, JsxElement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_jsx_opening_element(
        &mut self,
        node: Key<'id, JsxOpeningElement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_jsx_opening_element(
        &mut self,
        node: Key<'id, JsxOpeningElement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_jsx_closing_element(
        &mut self,
        node: Key<'id, JsxClosingElement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_jsx_closing_element(
        &mut self,
        node: Key<'id, JsxClosingElement>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_jsx_fragment(
        &mut self,
        node: Key<'id, JsxFragment>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_jsx_fragment(
        &mut self,
        node: Key<'id, JsxFragment>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_jsx_opening_fragment(
        &mut self,
        node: Key<'id, JsxOpeningFragment>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_jsx_opening_fragment(
        &mut self,
        node: Key<'id, JsxOpeningFragment>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_jsx_closing_fragment(
        &mut self,
        node: Key<'id, JsxClosingFragment>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_jsx_closing_fragment(
        &mut self,
        node: Key<'id, JsxClosingFragment>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_jsx_identifier(
        &mut self,
        node: Key<'id, JsxIdentifier>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_jsx_identifier(
        &mut self,
        node: Key<'id, JsxIdentifier>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_jsx_namespaced_name(
        &mut self,
        node: Key<'id, JsxNamespacedName>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_jsx_namespaced_name(
        &mut self,
        node: Key<'id, JsxNamespacedName>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_jsx_member_expression(
        &mut self,
        node: Key<'id, JsxMemberExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_jsx_member_expression(
        &mut self,
        node: Key<'id, JsxMemberExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_jsx_attribute(
        &mut self,
        node: Key<'id, JsxAttribute>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_jsx_attribute(
        &mut self,
        node: Key<'id, JsxAttribute>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_jsx_spread_attribute(
        &mut self,
        node: Key<'id, JsxSpreadAttribute>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_jsx_spread_attribute(
        &mut self,
        node: Key<'id, JsxSpreadAttribute>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_jsx_expression_container(
        &mut self,
        node: Key<'id, JsxExpressionContainer>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_jsx_expression_container(
        &mut self,
        node: Key<'id, JsxExpressionContainer>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_jsx_empty_expression(
        &mut self,
        node: Key<'id, JsxEmptyExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_jsx_empty_expression(
        &mut self,
        node: Key<'id, JsxEmptyExpression>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_jsx_text(
        &mut self,
        node: Key<'id, JsxText>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_jsx_text(
        &mut self,
        node: Key<'id, JsxText>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn enter_jsx_spread_child(
        &mut self,
        node: Key<'id, JsxSpreadChild>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
    #[inline]
    fn exit_jsx_spread_child(
        &mut self,
        node: Key<'id, JsxSpreadChild>,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
    }
}
/// Walks branded AST nodes and invokes their traversal hooks.
pub trait TraverseWith<'a, 'id, State = ()> {
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    );
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, Program> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_program(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, Stmt> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_stmt(self, ctx);
            walk_stmt(self, traverser, ctx);
            traverser.exit_stmt(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, Decl> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_decl(self, ctx);
            walk_decl(self, traverser, ctx);
            traverser.exit_decl(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, Expr> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_expr(self, ctx);
            walk_expr(self, traverser, ctx);
            traverser.exit_expr(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, BindingPattern> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_binding_pattern(self, ctx);
            walk_binding_pattern(self, traverser, ctx);
            traverser.exit_binding_pattern(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, AssignmentTarget> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_assignment_target(self, ctx);
            walk_assignment_target(self, traverser, ctx);
            traverser.exit_assignment_target(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, SimpleAssignmentTarget> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_simple_assignment_target(self, ctx);
            walk_simple_assignment_target(self, traverser, ctx);
            traverser.exit_simple_assignment_target(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, PropertyKey> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_property_key(self, ctx);
            walk_property_key(self, traverser, ctx);
            traverser.exit_property_key(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ModuleExportName> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_module_export_name(self, ctx);
            walk_module_export_name(self, traverser, ctx);
            traverser.exit_module_export_name(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, Argument> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_argument(self, ctx);
            walk_argument(self, traverser, ctx);
            traverser.exit_argument(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ObjectPropertyKind> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_object_property_kind(self, ctx);
            walk_object_property_kind(self, traverser, ctx);
            traverser.exit_object_property_kind(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ForStatementInit> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_for_statement_init(self, ctx);
            walk_for_statement_init(self, traverser, ctx);
            traverser.exit_for_statement_init(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ForStatementLeft> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_for_statement_left(self, ctx);
            walk_for_statement_left(self, traverser, ctx);
            traverser.exit_for_statement_left(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ArrowFunctionBody> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_arrow_function_body(self, ctx);
            walk_arrow_function_body(self, traverser, ctx);
            traverser.exit_arrow_function_body(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, FormalParameterItem> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_formal_parameter_item(self, ctx);
            walk_formal_parameter_item(self, traverser, ctx);
            traverser.exit_formal_parameter_item(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, FormalParameterPattern> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_formal_parameter_pattern(self, ctx);
            walk_formal_parameter_pattern(self, traverser, ctx);
            traverser.exit_formal_parameter_pattern(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ClassElement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_class_element(self, ctx);
            walk_class_element(self, traverser, ctx);
            traverser.exit_class_element(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ImportDeclarationSpecifier> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_import_declaration_specifier(self, ctx);
            walk_import_declaration_specifier(self, traverser, ctx);
            traverser.exit_import_declaration_specifier(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ExportDefaultDeclarationKind> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_export_default_declaration_kind(self, ctx);
            walk_export_default_declaration_kind(self, traverser, ctx);
            traverser.exit_export_default_declaration_kind(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, Super> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_super(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ThisExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_this_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, StringLiteral> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_string_literal(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, NumericLiteral> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_numeric_literal(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, BigIntLiteral> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_big_int_literal(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, BooleanLiteral> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_boolean_literal(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, NullLiteral> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_null_literal(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, RegExpLiteral> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_reg_exp_literal(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TemplateLiteral> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_template_literal(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TemplateElement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_template_element(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, IdentifierReference> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_identifier_reference(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, PrivateIdentifier> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_private_identifier(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, BindingIdentifier> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_binding_identifier(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, IdentifierName> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_identifier_name(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, LabelIdentifier> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_label_identifier(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, AssignmentPattern> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_assignment_pattern(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, BindingRestElement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_binding_rest_element(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ArrayPattern> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_array_pattern(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ObjectPattern> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_object_pattern(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, BindingProperty> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_binding_property(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, BinaryExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_binary_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, LogicalExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_logical_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ConditionalExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_conditional_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, UnaryExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_unary_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, UpdateExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_update_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, AssignmentExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_assignment_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, VariableDeclaration> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_variable_declaration(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, VariableDeclarator> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_variable_declarator(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, IfStatement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_if_statement(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, SwitchStatement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_switch_statement(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, SwitchCase> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_switch_case(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ForStatement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_for_statement(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ForInStatement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_for_in_statement(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ForOfStatement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_for_of_statement(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TryStatement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_try_statement(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, CatchClause> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_catch_clause(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, BreakStatement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_break_statement(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ContinueStatement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_continue_statement(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, LabeledStatement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_labeled_statement(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ExpressionStatement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_expression_statement(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ReturnStatement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_return_statement(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ThrowStatement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_throw_statement(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, DebuggerStatement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_debugger_statement(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, EmptyStatement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_empty_statement(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, Directive> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_directive(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, Decorator> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_decorator(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, Class> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_class(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ClassBody> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_class_body(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, MethodDefinition> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_method_definition(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, PropertyDefinition> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_property_definition(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, StaticBlock> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_static_block(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, Function> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_function(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, FunctionBody> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_function_body(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, BlockStatement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_block_statement(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, WhileStatement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_while_statement(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, DoWhileStatement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_do_while_statement(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, WithStatement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_with_statement(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, FormalParameters> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_formal_parameters(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, FormalParameter> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_formal_parameter(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, FormalParameterRest> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_formal_parameter_rest(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ArrayExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_array_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ObjectExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_object_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, SpreadElement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_spread_element(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ObjectProperty> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_object_property(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ParenthesizedExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_parenthesized_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ArrowFunctionExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_arrow_function_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, SequenceExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_sequence_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, MemberExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_member_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, CallExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_call_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ChainExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_chain_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TaggedTemplateExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_tagged_template_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, NewExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_new_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, AwaitExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_await_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, YieldExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_yield_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, MetaProperty> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_meta_property(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ImportExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_import_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ImportDeclaration> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_import_declaration(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ImportSpecifier> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_import_specifier(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ImportDefaultSpecifier> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_import_default_specifier(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ImportNamespaceSpecifier> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_import_namespace_specifier(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ImportAttribute> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_import_attribute(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ExportNamedDeclaration> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_export_named_declaration(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ExportDefaultDeclaration> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_export_default_declaration(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ExportAllDeclaration> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_export_all_declaration(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, ExportSpecifier> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_export_specifier(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, Hashbang> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_hashbang(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsType> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        if !T::VISIT_TS_TYPES {
            return;
        }
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_type(self, ctx);
            walk_ts_type(self, traverser, ctx);
            traverser.exit_ts_type(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsTypeName> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_type_name(self, ctx);
            walk_ts_type_name(self, traverser, ctx);
            traverser.exit_ts_type_name(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsQualifiedNameLeft> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_qualified_name_left(self, ctx);
            walk_ts_qualified_name_left(self, traverser, ctx);
            traverser.exit_ts_qualified_name_left(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsImportTypeQualifier> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_import_type_qualifier(self, ctx);
            walk_ts_import_type_qualifier(self, traverser, ctx);
            traverser.exit_ts_import_type_qualifier(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsTypeQueryExprName> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_type_query_expr_name(self, ctx);
            walk_ts_type_query_expr_name(self, traverser, ctx);
            traverser.exit_ts_type_query_expr_name(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsLiteral> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_literal(self, ctx);
            walk_ts_literal(self, traverser, ctx);
            traverser.exit_ts_literal(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsTupleElement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_tuple_element(self, ctx);
            walk_ts_tuple_element(self, traverser, ctx);
            traverser.exit_ts_tuple_element(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsTypeElement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_type_element(self, ctx);
            walk_ts_type_element(self, traverser, ctx);
            traverser.exit_ts_type_element(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsTypePredicateName> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_type_predicate_name(self, ctx);
            walk_ts_type_predicate_name(self, traverser, ctx);
            traverser.exit_ts_type_predicate_name(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsEnumMemberName> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_enum_member_name(self, ctx);
            walk_ts_enum_member_name(self, traverser, ctx);
            traverser.exit_ts_enum_member_name(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsModuleName> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_module_name(self, ctx);
            walk_ts_module_name(self, traverser, ctx);
            traverser.exit_ts_module_name(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsModuleBody> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_module_body(self, ctx);
            walk_ts_module_body(self, traverser, ctx);
            traverser.exit_ts_module_body(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsModuleReference> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_module_reference(self, ctx);
            walk_ts_module_reference(self, traverser, ctx);
            traverser.exit_ts_module_reference(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsFunction> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_function(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsMethodDefinition> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_method_definition(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsTypeAnnotation> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        if !T::VISIT_TS_TYPES {
            return;
        }
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_annotation(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsAnyKeyword> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_any_keyword(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsUnknownKeyword> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_unknown_keyword(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsNeverKeyword> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_never_keyword(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsVoidKeyword> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_void_keyword(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsNullKeyword> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_null_keyword(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsUndefinedKeyword> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_undefined_keyword(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsStringKeyword> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_string_keyword(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsNumberKeyword> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_number_keyword(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsBigIntKeyword> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_big_int_keyword(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsBooleanKeyword> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_boolean_keyword(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsSymbolKeyword> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_symbol_keyword(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsObjectKeyword> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_object_keyword(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsIntrinsicKeyword> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_intrinsic_keyword(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsThisType> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_this_type(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsTypeReference> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_reference(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsQualifiedName> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_qualified_name(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsTypeQuery> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_query(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsImportType> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_import_type(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsTypeParameter> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsTypeParameterDeclaration> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        if !T::VISIT_TS_TYPES {
            return;
        }
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter_declaration(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsTypeParameterInstantiation> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        if !T::VISIT_TS_TYPES {
            return;
        }
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter_instantiation(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsLiteralType> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_literal_type(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsTemplateLiteralType> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_template_literal_type(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsArrayType> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_array_type(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsIndexedAccessType> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_indexed_access_type(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsTupleType> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_tuple_type(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsNamedTupleMember> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_named_tuple_member(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsOptionalType> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_optional_type(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsRestType> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_rest_type(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsJsDocNullableType> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_js_doc_nullable_type(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsJsDocNonNullableType> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_js_doc_non_nullable_type(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsJsDocUnknownType> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_js_doc_unknown_type(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsUnionType> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_union_type(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsIntersectionType> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_intersection_type(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsConditionalType> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_conditional_type(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsInferType> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_infer_type(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsTypeOperator> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_operator(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsParenthesizedType> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_parenthesized_type(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsFunctionType> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_function_type(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsConstructorType> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_constructor_type(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsTypePredicate> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_predicate(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsTypeLiteral> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_literal(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsMappedType> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_mapped_type(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsPropertySignature> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_property_signature(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsMethodSignature> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_method_signature(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsCallSignatureDeclaration> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_call_signature_declaration(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsConstructSignatureDeclaration> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_construct_signature_declaration(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsIndexSignature> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        if !T::VISIT_TS_TYPES {
            return;
        }
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_index_signature(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsTypeAliasDeclaration> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        if !T::VISIT_TS_TYPES {
            return;
        }
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_alias_declaration(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsInterfaceDeclaration> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        if !T::VISIT_TS_TYPES {
            return;
        }
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_interface_declaration(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsInterfaceBody> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_interface_body(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsInterfaceHeritage> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_interface_heritage(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsClassImplements> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        if !T::VISIT_TS_TYPES {
            return;
        }
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_class_implements(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsEnumDeclaration> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_enum_declaration(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsEnumBody> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_enum_body(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsEnumMember> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_enum_member(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsModuleDeclaration> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_module_declaration(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsModuleBlock> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_module_block(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsGlobalDeclaration> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        if !T::VISIT_TS_TYPES {
            return;
        }
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_global_declaration(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsParameterProperty> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_parameter_property(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsThisParameter> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        if !T::VISIT_TS_TYPES {
            return;
        }
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_this_parameter(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsAsExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_as_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsSatisfiesExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_satisfies_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsTypeAssertion> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_assertion(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsNonNullExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_non_null_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsInstantiationExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_instantiation_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsExportAssignment> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_export_assignment(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsNamespaceExportDeclaration> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        if !T::VISIT_TS_TYPES {
            return;
        }
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_namespace_export_declaration(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsImportEqualsDeclaration> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_import_equals_declaration(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsExternalModuleReference> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_external_module_reference(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, TsIndexSignatureParameter> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_index_signature_parameter(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, JsxElementName> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_jsx_element_name(self, ctx);
            walk_jsx_element_name(self, traverser, ctx);
            traverser.exit_jsx_element_name(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, JsxMemberExpressionObject> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_jsx_member_expression_object(self, ctx);
            walk_jsx_member_expression_object(self, traverser, ctx);
            traverser.exit_jsx_member_expression_object(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, JsxAttributeName> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_jsx_attribute_name(self, ctx);
            walk_jsx_attribute_name(self, traverser, ctx);
            traverser.exit_jsx_attribute_name(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, JsxAttributeItem> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_jsx_attribute_item(self, ctx);
            walk_jsx_attribute_item(self, traverser, ctx);
            traverser.exit_jsx_attribute_item(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, JsxAttributeValue> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_jsx_attribute_value(self, ctx);
            walk_jsx_attribute_value(self, traverser, ctx);
            traverser.exit_jsx_attribute_value(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, JsxExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_jsx_expression(self, ctx);
            walk_jsx_expression(self, traverser, ctx);
            traverser.exit_jsx_expression(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, JsxChild> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_jsx_child(self, ctx);
            walk_jsx_child(self, traverser, ctx);
            traverser.exit_jsx_child(self, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, JsxElement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_jsx_element(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, JsxOpeningElement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_jsx_opening_element(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, JsxClosingElement> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_jsx_closing_element(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, JsxFragment> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_jsx_fragment(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, JsxOpeningFragment> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_jsx_opening_fragment(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, JsxClosingFragment> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_jsx_closing_fragment(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, JsxIdentifier> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_jsx_identifier(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, JsxNamespacedName> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_jsx_namespaced_name(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, JsxMemberExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_jsx_member_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, JsxAttribute> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_jsx_attribute(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, JsxSpreadAttribute> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_jsx_spread_attribute(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, JsxExpressionContainer> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_jsx_expression_container(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, JsxEmptyExpression> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_jsx_empty_expression(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, JsxText> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_jsx_text(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
impl<'a, 'id, State> TraverseWith<'a, 'id, State> for Key<'id, JsxSpreadChild> {
    #[inline]
    fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
    ) {
        {
            let node_id = (self).node_id();
            traverser.enter_node(node_id, ctx);
            walk_jsx_spread_child(self, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
}
#[inline]
fn walk_program<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, Program>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_program(node, ctx);
    let child = node.directives(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_directive(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.body(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_stmt(child, ctx);
            walk_stmt(child, traverser, ctx);
            traverser.exit_stmt(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.hashbang(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_hashbang(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_program(node, ctx);
}
#[inline]
fn walk_stmt<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, Stmt>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::BlockStatement => {
            walk_block_statement(Key::new(BlockStatement(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::BreakStatement => {
            walk_break_statement(Key::new(BreakStatement(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::ContinueStatement => {
            walk_continue_statement(
                Key::new(ContinueStatement(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::DebuggerStatement => {
            walk_debugger_statement(
                Key::new(DebuggerStatement(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::DoWhileStatement => {
            walk_do_while_statement(
                Key::new(DoWhileStatement(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::EmptyStatement => {
            walk_empty_statement(Key::new(EmptyStatement(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::ExpressionStatement => {
            walk_expression_statement(
                Key::new(ExpressionStatement(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::ForInStatement => {
            walk_for_in_statement(Key::new(ForInStatement(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::ForOfStatement => {
            walk_for_of_statement(Key::new(ForOfStatement(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::ForStatement => {
            walk_for_statement(Key::new(ForStatement(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::IfStatement => {
            walk_if_statement(Key::new(IfStatement(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::LabeledStatement => {
            walk_labeled_statement(
                Key::new(LabeledStatement(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::ReturnStatement => {
            walk_return_statement(
                Key::new(ReturnStatement(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::SwitchStatement => {
            walk_switch_statement(
                Key::new(SwitchStatement(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::ThrowStatement => {
            walk_throw_statement(Key::new(ThrowStatement(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TryStatement => {
            walk_try_statement(Key::new(TryStatement(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::WhileStatement => {
            walk_while_statement(Key::new(WhileStatement(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::WithStatement => {
            walk_with_statement(Key::new(WithStatement(node.raw.node_id())), traverser, ctx);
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
            traverser.enter_decl(Key::new(Decl(node.raw.node_id())), ctx);
            walk_decl(Key::new(Decl(node.raw.node_id())), traverser, ctx);
            traverser.exit_decl(Key::new(Decl(node.raw.node_id())), ctx);
        }
        NodeKind::ImportDeclaration => {
            walk_import_declaration(
                Key::new(ImportDeclaration(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::ExportNamedDeclaration => {
            walk_export_named_declaration(
                Key::new(ExportNamedDeclaration(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::ExportDefaultDeclaration => {
            walk_export_default_declaration(
                Key::new(ExportDefaultDeclaration(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::ExportAllDeclaration => {
            walk_export_all_declaration(
                Key::new(ExportAllDeclaration(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsExportAssignment => {
            walk_ts_export_assignment(
                Key::new(TsExportAssignment(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsNamespaceExportDeclaration => {
            walk_ts_namespace_export_declaration(
                Key::new(TsNamespaceExportDeclaration(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_decl<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, Decl>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::VariableDeclaration => {
            walk_variable_declaration(
                Key::new(VariableDeclaration(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::Function => {
            walk_function(Key::new(Function(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::Class => {
            walk_class(Key::new(Class(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsFunction => {
            walk_ts_function(Key::new(TsFunction(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsTypeAliasDeclaration => {
            walk_ts_type_alias_declaration(
                Key::new(TsTypeAliasDeclaration(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsInterfaceDeclaration => {
            walk_ts_interface_declaration(
                Key::new(TsInterfaceDeclaration(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsEnumDeclaration => {
            walk_ts_enum_declaration(
                Key::new(TsEnumDeclaration(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsModuleDeclaration => {
            walk_ts_module_declaration(
                Key::new(TsModuleDeclaration(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsGlobalDeclaration => {
            walk_ts_global_declaration(
                Key::new(TsGlobalDeclaration(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsImportEqualsDeclaration => {
            walk_ts_import_equals_declaration(
                Key::new(TsImportEqualsDeclaration(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_expr<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, Expr>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::IdentifierReference => {
            walk_identifier_reference(
                Key::new(IdentifierReference(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::ThisExpression => {
            walk_this_expression(Key::new(ThisExpression(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::Super => {
            walk_super(Key::new(Super(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::MetaProperty => {
            walk_meta_property(Key::new(MetaProperty(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::StringLiteral => {
            walk_string_literal(Key::new(StringLiteral(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::NumericLiteral => {
            walk_numeric_literal(Key::new(NumericLiteral(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::BigIntLiteral => {
            walk_big_int_literal(Key::new(BigIntLiteral(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::BooleanLiteral => {
            walk_boolean_literal(Key::new(BooleanLiteral(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::NullLiteral => {
            walk_null_literal(Key::new(NullLiteral(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::RegExpLiteral => {
            walk_reg_exp_literal(Key::new(RegExpLiteral(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TemplateLiteral => {
            walk_template_literal(
                Key::new(TemplateLiteral(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::BinaryExpression => {
            walk_binary_expression(
                Key::new(BinaryExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::LogicalExpression => {
            walk_logical_expression(
                Key::new(LogicalExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::UnaryExpression => {
            walk_unary_expression(
                Key::new(UnaryExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::UpdateExpression => {
            walk_update_expression(
                Key::new(UpdateExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::AssignmentExpression => {
            walk_assignment_expression(
                Key::new(AssignmentExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::ConditionalExpression => {
            walk_conditional_expression(
                Key::new(ConditionalExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::SequenceExpression => {
            walk_sequence_expression(
                Key::new(SequenceExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::MemberExpression => {
            walk_member_expression(
                Key::new(MemberExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::CallExpression => {
            walk_call_expression(Key::new(CallExpression(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::ChainExpression => {
            walk_chain_expression(
                Key::new(ChainExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::NewExpression => {
            walk_new_expression(Key::new(NewExpression(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TaggedTemplateExpression => {
            walk_tagged_template_expression(
                Key::new(TaggedTemplateExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::ArrowFunctionExpression => {
            walk_arrow_function_expression(
                Key::new(ArrowFunctionExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::ArrayExpression => {
            walk_array_expression(
                Key::new(ArrayExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::ObjectExpression => {
            walk_object_expression(
                Key::new(ObjectExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::ParenthesizedExpression => {
            walk_parenthesized_expression(
                Key::new(ParenthesizedExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::Function => {
            walk_function(Key::new(Function(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::Class => {
            walk_class(Key::new(Class(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::ImportExpression => {
            walk_import_expression(
                Key::new(ImportExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::AwaitExpression => {
            walk_await_expression(
                Key::new(AwaitExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::YieldExpression => {
            walk_yield_expression(
                Key::new(YieldExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::PrivateIdentifier => {
            walk_private_identifier(
                Key::new(PrivateIdentifier(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsAsExpression => {
            walk_ts_as_expression(Key::new(TsAsExpression(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsSatisfiesExpression => {
            walk_ts_satisfies_expression(
                Key::new(TsSatisfiesExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsTypeAssertion => {
            walk_ts_type_assertion(
                Key::new(TsTypeAssertion(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsNonNullExpression => {
            walk_ts_non_null_expression(
                Key::new(TsNonNullExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsInstantiationExpression => {
            walk_ts_instantiation_expression(
                Key::new(TsInstantiationExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::JsxElement => {
            walk_jsx_element(Key::new(JsxElement(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::JsxFragment => {
            walk_jsx_fragment(Key::new(JsxFragment(node.raw.node_id())), traverser, ctx);
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_binding_pattern<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, BindingPattern>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::BindingIdentifier => {
            walk_binding_identifier(
                Key::new(BindingIdentifier(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::IdentifierReference
        | NodeKind::MemberExpression
        | NodeKind::TsAsExpression
        | NodeKind::TsSatisfiesExpression
        | NodeKind::TsTypeAssertion
        | NodeKind::TsNonNullExpression => {
            traverser.enter_simple_assignment_target(
                Key::new(SimpleAssignmentTarget(node.raw.node_id())),
                ctx,
            );
            walk_simple_assignment_target(
                Key::new(SimpleAssignmentTarget(node.raw.node_id())),
                traverser,
                ctx,
            );
            traverser.exit_simple_assignment_target(
                Key::new(SimpleAssignmentTarget(node.raw.node_id())),
                ctx,
            );
        }
        NodeKind::AssignmentPattern => {
            walk_assignment_pattern(
                Key::new(AssignmentPattern(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::BindingRestElement => {
            walk_binding_rest_element(
                Key::new(BindingRestElement(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::ArrayPattern => {
            walk_array_pattern(Key::new(ArrayPattern(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::ObjectPattern => {
            walk_object_pattern(Key::new(ObjectPattern(node.raw.node_id())), traverser, ctx);
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_assignment_target<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, AssignmentTarget>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::IdentifierReference
        | NodeKind::MemberExpression
        | NodeKind::TsAsExpression
        | NodeKind::TsSatisfiesExpression
        | NodeKind::TsTypeAssertion
        | NodeKind::TsNonNullExpression => {
            traverser.enter_simple_assignment_target(
                Key::new(SimpleAssignmentTarget(node.raw.node_id())),
                ctx,
            );
            walk_simple_assignment_target(
                Key::new(SimpleAssignmentTarget(node.raw.node_id())),
                traverser,
                ctx,
            );
            traverser.exit_simple_assignment_target(
                Key::new(SimpleAssignmentTarget(node.raw.node_id())),
                ctx,
            );
        }
        NodeKind::ArrayPattern => {
            walk_array_pattern(Key::new(ArrayPattern(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::ObjectPattern => {
            walk_object_pattern(Key::new(ObjectPattern(node.raw.node_id())), traverser, ctx);
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_simple_assignment_target<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, SimpleAssignmentTarget>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::IdentifierReference => {
            walk_identifier_reference(
                Key::new(IdentifierReference(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::MemberExpression => {
            walk_member_expression(
                Key::new(MemberExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsAsExpression => {
            walk_ts_as_expression(Key::new(TsAsExpression(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsSatisfiesExpression => {
            walk_ts_satisfies_expression(
                Key::new(TsSatisfiesExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsTypeAssertion => {
            walk_ts_type_assertion(
                Key::new(TsTypeAssertion(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsNonNullExpression => {
            walk_ts_non_null_expression(
                Key::new(TsNonNullExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_property_key<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, PropertyKey>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::IdentifierName => {
            walk_identifier_name(Key::new(IdentifierName(node.raw.node_id())), traverser, ctx);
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
            traverser.enter_expr(Key::new(Expr(node.raw.node_id())), ctx);
            walk_expr(Key::new(Expr(node.raw.node_id())), traverser, ctx);
            traverser.exit_expr(Key::new(Expr(node.raw.node_id())), ctx);
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_module_export_name<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ModuleExportName>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::IdentifierName => {
            walk_identifier_name(Key::new(IdentifierName(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::StringLiteral => {
            walk_string_literal(Key::new(StringLiteral(node.raw.node_id())), traverser, ctx);
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_argument<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, Argument>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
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
            traverser.enter_expr(Key::new(Expr(node.raw.node_id())), ctx);
            walk_expr(Key::new(Expr(node.raw.node_id())), traverser, ctx);
            traverser.exit_expr(Key::new(Expr(node.raw.node_id())), ctx);
        }
        NodeKind::SpreadElement => {
            walk_spread_element(Key::new(SpreadElement(node.raw.node_id())), traverser, ctx);
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_object_property_kind<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ObjectPropertyKind>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::ObjectProperty => {
            walk_object_property(Key::new(ObjectProperty(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::SpreadElement => {
            walk_spread_element(Key::new(SpreadElement(node.raw.node_id())), traverser, ctx);
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_for_statement_init<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ForStatementInit>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::VariableDeclaration => {
            walk_variable_declaration(
                Key::new(VariableDeclaration(node.raw.node_id())),
                traverser,
                ctx,
            );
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
            traverser.enter_expr(Key::new(Expr(node.raw.node_id())), ctx);
            walk_expr(Key::new(Expr(node.raw.node_id())), traverser, ctx);
            traverser.exit_expr(Key::new(Expr(node.raw.node_id())), ctx);
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_for_statement_left<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ForStatementLeft>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::VariableDeclaration => {
            walk_variable_declaration(
                Key::new(VariableDeclaration(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::IdentifierReference
        | NodeKind::MemberExpression
        | NodeKind::TsAsExpression
        | NodeKind::TsSatisfiesExpression
        | NodeKind::TsTypeAssertion
        | NodeKind::TsNonNullExpression
        | NodeKind::ArrayPattern
        | NodeKind::ObjectPattern => {
            traverser.enter_assignment_target(Key::new(AssignmentTarget(node.raw.node_id())), ctx);
            walk_assignment_target(
                Key::new(AssignmentTarget(node.raw.node_id())),
                traverser,
                ctx,
            );
            traverser.exit_assignment_target(Key::new(AssignmentTarget(node.raw.node_id())), ctx);
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_arrow_function_body<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ArrowFunctionBody>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::FunctionBody => {
            walk_function_body(Key::new(FunctionBody(node.raw.node_id())), traverser, ctx);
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
            traverser.enter_expr(Key::new(Expr(node.raw.node_id())), ctx);
            walk_expr(Key::new(Expr(node.raw.node_id())), traverser, ctx);
            traverser.exit_expr(Key::new(Expr(node.raw.node_id())), ctx);
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_formal_parameter_item<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, FormalParameterItem>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::FormalParameter => {
            walk_formal_parameter(
                Key::new(FormalParameter(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsParameterProperty => {
            walk_ts_parameter_property(
                Key::new(TsParameterProperty(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_formal_parameter_pattern<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, FormalParameterPattern>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::BindingIdentifier => {
            walk_binding_identifier(
                Key::new(BindingIdentifier(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::ArrayPattern => {
            walk_array_pattern(Key::new(ArrayPattern(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::ObjectPattern => {
            walk_object_pattern(Key::new(ObjectPattern(node.raw.node_id())), traverser, ctx);
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_class_element<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ClassElement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::MethodDefinition => {
            walk_method_definition(
                Key::new(MethodDefinition(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::PropertyDefinition => {
            walk_property_definition(
                Key::new(PropertyDefinition(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::StaticBlock => {
            walk_static_block(Key::new(StaticBlock(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsMethodDefinition => {
            walk_ts_method_definition(
                Key::new(TsMethodDefinition(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsIndexSignature => {
            walk_ts_index_signature(
                Key::new(TsIndexSignature(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_import_declaration_specifier<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ImportDeclarationSpecifier>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::ImportSpecifier => {
            walk_import_specifier(
                Key::new(ImportSpecifier(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::ImportDefaultSpecifier => {
            walk_import_default_specifier(
                Key::new(ImportDefaultSpecifier(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::ImportNamespaceSpecifier => {
            walk_import_namespace_specifier(
                Key::new(ImportNamespaceSpecifier(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_export_default_declaration_kind<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ExportDefaultDeclarationKind>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::Function => {
            let concrete = Key::new(Function(node.raw.node_id()));
            if concrete.function_type(ctx.ast) == FunctionType::FunctionDeclaration {
                walk_function(concrete, traverser, ctx);
            } else {
                {
                    traverser.enter_expr(Key::new(Expr(node.raw.node_id())), ctx);
                    walk_expr(Key::new(Expr(node.raw.node_id())), traverser, ctx);
                    traverser.exit_expr(Key::new(Expr(node.raw.node_id())), ctx);
                }
            }
        }
        NodeKind::Class => {
            let concrete = Key::new(Class(node.raw.node_id()));
            if concrete.class_type(ctx.ast) == ClassType::ClassDeclaration {
                walk_class(concrete, traverser, ctx);
            } else {
                {
                    traverser.enter_expr(Key::new(Expr(node.raw.node_id())), ctx);
                    walk_expr(Key::new(Expr(node.raw.node_id())), traverser, ctx);
                    traverser.exit_expr(Key::new(Expr(node.raw.node_id())), ctx);
                }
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
            traverser.enter_expr(Key::new(Expr(node.raw.node_id())), ctx);
            walk_expr(Key::new(Expr(node.raw.node_id())), traverser, ctx);
            traverser.exit_expr(Key::new(Expr(node.raw.node_id())), ctx);
        }
        NodeKind::TsFunction => {
            walk_ts_function(Key::new(TsFunction(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsInterfaceDeclaration => {
            walk_ts_interface_declaration(
                Key::new(TsInterfaceDeclaration(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_super<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, Super>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_super(node, ctx);
    traverser.exit_super(node, ctx);
}
#[inline]
fn walk_this_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ThisExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_this_expression(node, ctx);
    traverser.exit_this_expression(node, ctx);
}
#[inline]
fn walk_string_literal<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, StringLiteral>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_string_literal(node, ctx);
    traverser.exit_string_literal(node, ctx);
}
#[inline]
fn walk_numeric_literal<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, NumericLiteral>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_numeric_literal(node, ctx);
    traverser.exit_numeric_literal(node, ctx);
}
#[inline]
fn walk_big_int_literal<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, BigIntLiteral>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_big_int_literal(node, ctx);
    traverser.exit_big_int_literal(node, ctx);
}
#[inline]
fn walk_boolean_literal<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, BooleanLiteral>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_boolean_literal(node, ctx);
    traverser.exit_boolean_literal(node, ctx);
}
#[inline]
fn walk_null_literal<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, NullLiteral>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_null_literal(node, ctx);
    traverser.exit_null_literal(node, ctx);
}
#[inline]
fn walk_reg_exp_literal<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, RegExpLiteral>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_reg_exp_literal(node, ctx);
    traverser.exit_reg_exp_literal(node, ctx);
}
#[inline]
fn walk_template_literal<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TemplateLiteral>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_template_literal(node, ctx);
    let child = node.quasis(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_template_element(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.expressions(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_expr(child, ctx);
            walk_expr(child, traverser, ctx);
            traverser.exit_expr(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_template_literal(node, ctx);
}
#[inline]
fn walk_template_element<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TemplateElement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_template_element(node, ctx);
    traverser.exit_template_element(node, ctx);
}
#[inline]
fn walk_identifier_reference<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, IdentifierReference>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_identifier_reference(node, ctx);
    traverser.exit_identifier_reference(node, ctx);
}
#[inline]
fn walk_private_identifier<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, PrivateIdentifier>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_private_identifier(node, ctx);
    traverser.exit_private_identifier(node, ctx);
}
#[inline]
fn walk_binding_identifier<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, BindingIdentifier>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_binding_identifier(node, ctx);
    traverser.exit_binding_identifier(node, ctx);
}
#[inline]
fn walk_identifier_name<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, IdentifierName>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_identifier_name(node, ctx);
    traverser.exit_identifier_name(node, ctx);
}
#[inline]
fn walk_label_identifier<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, LabelIdentifier>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_label_identifier(node, ctx);
    traverser.exit_label_identifier(node, ctx);
}
#[inline]
fn walk_assignment_pattern<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, AssignmentPattern>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_assignment_pattern(node, ctx);
    let child = node.left(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_binding_pattern(child, ctx);
        walk_binding_pattern(child, traverser, ctx);
        traverser.exit_binding_pattern(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.right(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_assignment_pattern(node, ctx);
}
#[inline]
fn walk_binding_rest_element<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, BindingRestElement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_binding_rest_element(node, ctx);
    let child = node.argument(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_binding_pattern(child, ctx);
        walk_binding_pattern(child, traverser, ctx);
        traverser.exit_binding_pattern(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_binding_rest_element(node, ctx);
}
#[inline]
fn walk_array_pattern<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ArrayPattern>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_array_pattern(node, ctx);
    let child = node.elements(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        if let Some(child) = child {
            {
                let node_id = (child).node_id();
                traverser.enter_node(node_id, ctx);
                traverser.enter_binding_pattern(child, ctx);
                walk_binding_pattern(child, traverser, ctx);
                traverser.exit_binding_pattern(child, ctx);
                traverser.exit_node(node_id, ctx);
            }
        }
    }
    let child = node.rest(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_binding_rest_element(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_array_pattern(node, ctx);
}
#[inline]
fn walk_object_pattern<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ObjectPattern>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_object_pattern(node, ctx);
    let child = node.properties(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_binding_property(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.rest(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_binding_rest_element(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_object_pattern(node, ctx);
}
#[inline]
fn walk_binding_property<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, BindingProperty>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_binding_property(node, ctx);
    let child = node.key(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_property_key(child, ctx);
        walk_property_key(child, traverser, ctx);
        traverser.exit_property_key(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.value(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_binding_pattern(child, ctx);
        walk_binding_pattern(child, traverser, ctx);
        traverser.exit_binding_pattern(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_binding_property(node, ctx);
}
#[inline]
fn walk_binary_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, BinaryExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_binary_expression(node, ctx);
    let child = node.left(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.right(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_binary_expression(node, ctx);
}
#[inline]
fn walk_logical_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, LogicalExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_logical_expression(node, ctx);
    let child = node.left(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.right(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_logical_expression(node, ctx);
}
#[inline]
fn walk_conditional_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ConditionalExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_conditional_expression(node, ctx);
    let child = node.test(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.consequent(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.alternate(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_conditional_expression(node, ctx);
}
#[inline]
fn walk_unary_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, UnaryExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_unary_expression(node, ctx);
    let child = node.argument(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_unary_expression(node, ctx);
}
#[inline]
fn walk_update_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, UpdateExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_update_expression(node, ctx);
    let child = node.argument(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_simple_assignment_target(child, ctx);
        walk_simple_assignment_target(child, traverser, ctx);
        traverser.exit_simple_assignment_target(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_update_expression(node, ctx);
}
#[inline]
fn walk_assignment_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, AssignmentExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_assignment_expression(node, ctx);
    let child = node.left(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_assignment_target(child, ctx);
        walk_assignment_target(child, traverser, ctx);
        traverser.exit_assignment_target(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.right(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_assignment_expression(node, ctx);
}
#[inline]
fn walk_variable_declaration<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, VariableDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_variable_declaration(node, ctx);
    let child = node.declarators(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_variable_declarator(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_variable_declaration(node, ctx);
}
#[inline]
fn walk_variable_declarator<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, VariableDeclarator>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_variable_declarator(node, ctx);
    let child = node.id(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_binding_pattern(child, ctx);
        walk_binding_pattern(child, traverser, ctx);
        traverser.exit_binding_pattern(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.type_annotation(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_annotation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.init(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_expr(child, ctx);
            walk_expr(child, traverser, ctx);
            traverser.exit_expr(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_variable_declarator(node, ctx);
}
#[inline]
fn walk_if_statement<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, IfStatement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_if_statement(node, ctx);
    let child = node.test(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.consequent(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_stmt(child, ctx);
        walk_stmt(child, traverser, ctx);
        traverser.exit_stmt(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.alternate(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_stmt(child, ctx);
            walk_stmt(child, traverser, ctx);
            traverser.exit_stmt(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_if_statement(node, ctx);
}
#[inline]
fn walk_switch_statement<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, SwitchStatement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_switch_statement(node, ctx);
    let child = node.discriminant(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.cases(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_switch_case(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_switch_statement(node, ctx);
}
#[inline]
fn walk_switch_case<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, SwitchCase>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_switch_case(node, ctx);
    let child = node.test(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_expr(child, ctx);
            walk_expr(child, traverser, ctx);
            traverser.exit_expr(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.consequent(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_stmt(child, ctx);
            walk_stmt(child, traverser, ctx);
            traverser.exit_stmt(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_switch_case(node, ctx);
}
#[inline]
fn walk_for_statement<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ForStatement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_for_statement(node, ctx);
    let child = node.init(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_for_statement_init(child, ctx);
            walk_for_statement_init(child, traverser, ctx);
            traverser.exit_for_statement_init(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.test(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_expr(child, ctx);
            walk_expr(child, traverser, ctx);
            traverser.exit_expr(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.update(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_expr(child, ctx);
            walk_expr(child, traverser, ctx);
            traverser.exit_expr(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.body(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_stmt(child, ctx);
        walk_stmt(child, traverser, ctx);
        traverser.exit_stmt(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_for_statement(node, ctx);
}
#[inline]
fn walk_for_in_statement<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ForInStatement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_for_in_statement(node, ctx);
    let child = node.left(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_for_statement_left(child, ctx);
        walk_for_statement_left(child, traverser, ctx);
        traverser.exit_for_statement_left(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.right(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.body(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_stmt(child, ctx);
        walk_stmt(child, traverser, ctx);
        traverser.exit_stmt(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_for_in_statement(node, ctx);
}
#[inline]
fn walk_for_of_statement<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ForOfStatement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_for_of_statement(node, ctx);
    let child = node.left(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_for_statement_left(child, ctx);
        walk_for_statement_left(child, traverser, ctx);
        traverser.exit_for_statement_left(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.right(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.body(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_stmt(child, ctx);
        walk_stmt(child, traverser, ctx);
        traverser.exit_stmt(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_for_of_statement(node, ctx);
}
#[inline]
fn walk_try_statement<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TryStatement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_try_statement(node, ctx);
    let child = node.block(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_block_statement(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.handler(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_catch_clause(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.finalizer(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_block_statement(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_try_statement(node, ctx);
}
#[inline]
fn walk_catch_clause<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, CatchClause>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_catch_clause(node, ctx);
    let child = node.param(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_binding_pattern(child, ctx);
            walk_binding_pattern(child, traverser, ctx);
            traverser.exit_binding_pattern(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.type_annotation(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_annotation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.body(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_block_statement(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_catch_clause(node, ctx);
}
#[inline]
fn walk_break_statement<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, BreakStatement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_break_statement(node, ctx);
    let child = node.label(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_label_identifier(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_break_statement(node, ctx);
}
#[inline]
fn walk_continue_statement<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ContinueStatement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_continue_statement(node, ctx);
    let child = node.label(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_label_identifier(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_continue_statement(node, ctx);
}
#[inline]
fn walk_labeled_statement<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, LabeledStatement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_labeled_statement(node, ctx);
    let child = node.label(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_label_identifier(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.body(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_stmt(child, ctx);
        walk_stmt(child, traverser, ctx);
        traverser.exit_stmt(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_labeled_statement(node, ctx);
}
#[inline]
fn walk_expression_statement<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ExpressionStatement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_expression_statement(node, ctx);
    let child = node.expression(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_expression_statement(node, ctx);
}
#[inline]
fn walk_return_statement<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ReturnStatement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_return_statement(node, ctx);
    let child = node.argument(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_expr(child, ctx);
            walk_expr(child, traverser, ctx);
            traverser.exit_expr(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_return_statement(node, ctx);
}
#[inline]
fn walk_throw_statement<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ThrowStatement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_throw_statement(node, ctx);
    let child = node.argument(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_throw_statement(node, ctx);
}
#[inline]
fn walk_debugger_statement<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, DebuggerStatement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_debugger_statement(node, ctx);
    traverser.exit_debugger_statement(node, ctx);
}
#[inline]
fn walk_empty_statement<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, EmptyStatement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_empty_statement(node, ctx);
    traverser.exit_empty_statement(node, ctx);
}
#[inline]
fn walk_directive<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, Directive>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_directive(node, ctx);
    let child = node.expression(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_string_literal(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_directive(node, ctx);
}
#[inline]
fn walk_decorator<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, Decorator>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_decorator(node, ctx);
    let child = node.expression(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_decorator(node, ctx);
}
#[inline]
fn walk_class<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, Class>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_class(node, ctx);
    let child = node.decorators(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_decorator(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.id(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_binding_identifier(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.type_parameters(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter_declaration(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.super_class(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_expr(child, ctx);
            walk_expr(child, traverser, ctx);
            traverser.exit_expr(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.super_type_arguments(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter_instantiation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.implements(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_class_implements(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.body(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_class_body(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_class(node, ctx);
}
#[inline]
fn walk_class_body<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ClassBody>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_class_body(node, ctx);
    let child = node.body(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_class_element(child, ctx);
            walk_class_element(child, traverser, ctx);
            traverser.exit_class_element(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_class_body(node, ctx);
}
#[inline]
fn walk_method_definition<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, MethodDefinition>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_method_definition(node, ctx);
    let child = node.decorators(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_decorator(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.key(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_property_key(child, ctx);
        walk_property_key(child, traverser, ctx);
        traverser.exit_property_key(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.value(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_function(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_method_definition(node, ctx);
}
#[inline]
fn walk_property_definition<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, PropertyDefinition>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_property_definition(node, ctx);
    let child = node.decorators(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_decorator(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.key(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_property_key(child, ctx);
        walk_property_key(child, traverser, ctx);
        traverser.exit_property_key(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.type_annotation(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_annotation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.value(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_expr(child, ctx);
            walk_expr(child, traverser, ctx);
            traverser.exit_expr(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_property_definition(node, ctx);
}
#[inline]
fn walk_static_block<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, StaticBlock>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_static_block(node, ctx);
    let child = node.body(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_stmt(child, ctx);
            walk_stmt(child, traverser, ctx);
            traverser.exit_stmt(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_static_block(node, ctx);
}
#[inline]
fn walk_function<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, Function>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_function(node, ctx);
    let child = node.id(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_binding_identifier(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.type_parameters(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter_declaration(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.this_param(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_this_parameter(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.params(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_formal_parameters(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.return_type(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_annotation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.body(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_function_body(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_function(node, ctx);
}
#[inline]
fn walk_function_body<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, FunctionBody>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_function_body(node, ctx);
    let child = node.directives(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_directive(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.body(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_stmt(child, ctx);
            walk_stmt(child, traverser, ctx);
            traverser.exit_stmt(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_function_body(node, ctx);
}
#[inline]
fn walk_block_statement<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, BlockStatement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_block_statement(node, ctx);
    let child = node.body(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_stmt(child, ctx);
            walk_stmt(child, traverser, ctx);
            traverser.exit_stmt(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_block_statement(node, ctx);
}
#[inline]
fn walk_while_statement<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, WhileStatement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_while_statement(node, ctx);
    let child = node.test(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.body(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_stmt(child, ctx);
        walk_stmt(child, traverser, ctx);
        traverser.exit_stmt(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_while_statement(node, ctx);
}
#[inline]
fn walk_do_while_statement<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, DoWhileStatement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_do_while_statement(node, ctx);
    let child = node.body(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_stmt(child, ctx);
        walk_stmt(child, traverser, ctx);
        traverser.exit_stmt(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.test(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_do_while_statement(node, ctx);
}
#[inline]
fn walk_with_statement<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, WithStatement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_with_statement(node, ctx);
    let child = node.object(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.body(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_stmt(child, ctx);
        walk_stmt(child, traverser, ctx);
        traverser.exit_stmt(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_with_statement(node, ctx);
}
#[inline]
fn walk_formal_parameters<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, FormalParameters>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_formal_parameters(node, ctx);
    let child = node.items(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_formal_parameter_item(child, ctx);
            walk_formal_parameter_item(child, traverser, ctx);
            traverser.exit_formal_parameter_item(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.rest(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_formal_parameter_rest(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_formal_parameters(node, ctx);
}
#[inline]
fn walk_formal_parameter<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, FormalParameter>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_formal_parameter(node, ctx);
    let child = node.decorators(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_decorator(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.pattern(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_formal_parameter_pattern(child, ctx);
        walk_formal_parameter_pattern(child, traverser, ctx);
        traverser.exit_formal_parameter_pattern(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.type_annotation(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_annotation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.initializer(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_expr(child, ctx);
            walk_expr(child, traverser, ctx);
            traverser.exit_expr(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_formal_parameter(node, ctx);
}
#[inline]
fn walk_formal_parameter_rest<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, FormalParameterRest>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_formal_parameter_rest(node, ctx);
    let child = node.decorators(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_decorator(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.argument(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_formal_parameter_pattern(child, ctx);
        walk_formal_parameter_pattern(child, traverser, ctx);
        traverser.exit_formal_parameter_pattern(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.type_annotation(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_annotation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_formal_parameter_rest(node, ctx);
}
#[inline]
fn walk_array_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ArrayExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_array_expression(node, ctx);
    let child = node.elements(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        if let Some(child) = child {
            {
                let node_id = (child).node_id();
                traverser.enter_node(node_id, ctx);
                traverser.enter_argument(child, ctx);
                walk_argument(child, traverser, ctx);
                traverser.exit_argument(child, ctx);
                traverser.exit_node(node_id, ctx);
            }
        }
    }
    traverser.exit_array_expression(node, ctx);
}
#[inline]
fn walk_object_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ObjectExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_object_expression(node, ctx);
    let child = node.properties(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_object_property_kind(child, ctx);
            walk_object_property_kind(child, traverser, ctx);
            traverser.exit_object_property_kind(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_object_expression(node, ctx);
}
#[inline]
fn walk_spread_element<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, SpreadElement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_spread_element(node, ctx);
    let child = node.argument(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_spread_element(node, ctx);
}
#[inline]
fn walk_object_property<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ObjectProperty>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_object_property(node, ctx);
    let child = node.key(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_property_key(child, ctx);
        walk_property_key(child, traverser, ctx);
        traverser.exit_property_key(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.value(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_object_property(node, ctx);
}
#[inline]
fn walk_parenthesized_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ParenthesizedExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_parenthesized_expression(node, ctx);
    let child = node.expression(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_parenthesized_expression(node, ctx);
}
#[inline]
fn walk_arrow_function_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ArrowFunctionExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_arrow_function_expression(node, ctx);
    let child = node.type_parameters(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter_declaration(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.params(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_formal_parameters(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.return_type(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_annotation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.body(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_arrow_function_body(child, ctx);
        walk_arrow_function_body(child, traverser, ctx);
        traverser.exit_arrow_function_body(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_arrow_function_expression(node, ctx);
}
#[inline]
fn walk_sequence_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, SequenceExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_sequence_expression(node, ctx);
    let child = node.expressions(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_expr(child, ctx);
            walk_expr(child, traverser, ctx);
            traverser.exit_expr(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_sequence_expression(node, ctx);
}
#[inline]
fn walk_member_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, MemberExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_member_expression(node, ctx);
    let child = node.object(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.property(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_property_key(child, ctx);
        walk_property_key(child, traverser, ctx);
        traverser.exit_property_key(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_member_expression(node, ctx);
}
#[inline]
fn walk_call_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, CallExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_call_expression(node, ctx);
    let child = node.callee(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.type_arguments(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter_instantiation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.arguments(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_argument(child, ctx);
            walk_argument(child, traverser, ctx);
            traverser.exit_argument(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_call_expression(node, ctx);
}
#[inline]
fn walk_chain_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ChainExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_chain_expression(node, ctx);
    let child = node.expression(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_chain_expression(node, ctx);
}
#[inline]
fn walk_tagged_template_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TaggedTemplateExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_tagged_template_expression(node, ctx);
    let child = node.tag(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.type_arguments(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter_instantiation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.quasi(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_template_literal(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_tagged_template_expression(node, ctx);
}
#[inline]
fn walk_new_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, NewExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_new_expression(node, ctx);
    let child = node.callee(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.type_arguments(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter_instantiation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.arguments(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_argument(child, ctx);
            walk_argument(child, traverser, ctx);
            traverser.exit_argument(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_new_expression(node, ctx);
}
#[inline]
fn walk_await_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, AwaitExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_await_expression(node, ctx);
    let child = node.argument(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_await_expression(node, ctx);
}
#[inline]
fn walk_yield_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, YieldExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_yield_expression(node, ctx);
    let child = node.argument(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_expr(child, ctx);
            walk_expr(child, traverser, ctx);
            traverser.exit_expr(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_yield_expression(node, ctx);
}
#[inline]
fn walk_meta_property<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, MetaProperty>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_meta_property(node, ctx);
    let child = node.meta(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_identifier_name(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.property(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_identifier_name(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_meta_property(node, ctx);
}
#[inline]
fn walk_import_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ImportExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_import_expression(node, ctx);
    let child = node.source(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.options(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_expr(child, ctx);
            walk_expr(child, traverser, ctx);
            traverser.exit_expr(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_import_expression(node, ctx);
}
#[inline]
fn walk_import_declaration<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ImportDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_import_declaration(node, ctx);
    let child = node.specifiers(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_import_declaration_specifier(child, ctx);
            walk_import_declaration_specifier(child, traverser, ctx);
            traverser.exit_import_declaration_specifier(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.source(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_string_literal(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.attributes(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_import_attribute(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_import_declaration(node, ctx);
}
#[inline]
fn walk_import_specifier<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ImportSpecifier>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_import_specifier(node, ctx);
    let child = node.imported(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_module_export_name(child, ctx);
        walk_module_export_name(child, traverser, ctx);
        traverser.exit_module_export_name(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.local(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_binding_identifier(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_import_specifier(node, ctx);
}
#[inline]
fn walk_import_default_specifier<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ImportDefaultSpecifier>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_import_default_specifier(node, ctx);
    let child = node.local(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_binding_identifier(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_import_default_specifier(node, ctx);
}
#[inline]
fn walk_import_namespace_specifier<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ImportNamespaceSpecifier>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_import_namespace_specifier(node, ctx);
    let child = node.local(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_binding_identifier(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_import_namespace_specifier(node, ctx);
}
#[inline]
fn walk_import_attribute<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ImportAttribute>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_import_attribute(node, ctx);
    let child = node.key(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_module_export_name(child, ctx);
        walk_module_export_name(child, traverser, ctx);
        traverser.exit_module_export_name(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.value(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_string_literal(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_import_attribute(node, ctx);
}
#[inline]
fn walk_export_named_declaration<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ExportNamedDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_export_named_declaration(node, ctx);
    let child = node.declaration(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_decl(child, ctx);
            walk_decl(child, traverser, ctx);
            traverser.exit_decl(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.specifiers(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_export_specifier(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.source(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_string_literal(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.attributes(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_import_attribute(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_export_named_declaration(node, ctx);
}
#[inline]
fn walk_export_default_declaration<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ExportDefaultDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_export_default_declaration(node, ctx);
    let child = node.declaration(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_export_default_declaration_kind(child, ctx);
        walk_export_default_declaration_kind(child, traverser, ctx);
        traverser.exit_export_default_declaration_kind(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_export_default_declaration(node, ctx);
}
#[inline]
fn walk_export_all_declaration<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ExportAllDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_export_all_declaration(node, ctx);
    let child = node.exported(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_module_export_name(child, ctx);
            walk_module_export_name(child, traverser, ctx);
            traverser.exit_module_export_name(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.source(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_string_literal(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.attributes(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_import_attribute(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_export_all_declaration(node, ctx);
}
#[inline]
fn walk_export_specifier<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, ExportSpecifier>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_export_specifier(node, ctx);
    let child = node.local(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_module_export_name(child, ctx);
        walk_module_export_name(child, traverser, ctx);
        traverser.exit_module_export_name(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.exported(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_module_export_name(child, ctx);
        walk_module_export_name(child, traverser, ctx);
        traverser.exit_module_export_name(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_export_specifier(node, ctx);
}
#[inline]
fn walk_hashbang<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, Hashbang>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_hashbang(node, ctx);
    traverser.exit_hashbang(node, ctx);
}
#[inline]
fn walk_ts_type<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsType>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    if !T::VISIT_TS_TYPES {
        return;
    }
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::TsAnyKeyword => {
            walk_ts_any_keyword(Key::new(TsAnyKeyword(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsUnknownKeyword => {
            walk_ts_unknown_keyword(
                Key::new(TsUnknownKeyword(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsNeverKeyword => {
            walk_ts_never_keyword(Key::new(TsNeverKeyword(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsVoidKeyword => {
            walk_ts_void_keyword(Key::new(TsVoidKeyword(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsNullKeyword => {
            walk_ts_null_keyword(Key::new(TsNullKeyword(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsUndefinedKeyword => {
            walk_ts_undefined_keyword(
                Key::new(TsUndefinedKeyword(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsStringKeyword => {
            walk_ts_string_keyword(
                Key::new(TsStringKeyword(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsNumberKeyword => {
            walk_ts_number_keyword(
                Key::new(TsNumberKeyword(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsBigIntKeyword => {
            walk_ts_big_int_keyword(
                Key::new(TsBigIntKeyword(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsBooleanKeyword => {
            walk_ts_boolean_keyword(
                Key::new(TsBooleanKeyword(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsSymbolKeyword => {
            walk_ts_symbol_keyword(
                Key::new(TsSymbolKeyword(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsObjectKeyword => {
            walk_ts_object_keyword(
                Key::new(TsObjectKeyword(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsIntrinsicKeyword => {
            walk_ts_intrinsic_keyword(
                Key::new(TsIntrinsicKeyword(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsThisType => {
            walk_ts_this_type(Key::new(TsThisType(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsTypeReference => {
            walk_ts_type_reference(
                Key::new(TsTypeReference(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsTypeQuery => {
            walk_ts_type_query(Key::new(TsTypeQuery(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsImportType => {
            walk_ts_import_type(Key::new(TsImportType(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsLiteralType => {
            walk_ts_literal_type(Key::new(TsLiteralType(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsTemplateLiteralType => {
            walk_ts_template_literal_type(
                Key::new(TsTemplateLiteralType(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsArrayType => {
            walk_ts_array_type(Key::new(TsArrayType(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsIndexedAccessType => {
            walk_ts_indexed_access_type(
                Key::new(TsIndexedAccessType(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsTupleType => {
            walk_ts_tuple_type(Key::new(TsTupleType(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsOptionalType => {
            walk_ts_optional_type(Key::new(TsOptionalType(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsRestType => {
            walk_ts_rest_type(Key::new(TsRestType(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsJsDocNullableType => {
            walk_ts_js_doc_nullable_type(
                Key::new(TsJsDocNullableType(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsJsDocNonNullableType => {
            walk_ts_js_doc_non_nullable_type(
                Key::new(TsJsDocNonNullableType(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsJsDocUnknownType => {
            walk_ts_js_doc_unknown_type(
                Key::new(TsJsDocUnknownType(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsUnionType => {
            walk_ts_union_type(Key::new(TsUnionType(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsIntersectionType => {
            walk_ts_intersection_type(
                Key::new(TsIntersectionType(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsConditionalType => {
            walk_ts_conditional_type(
                Key::new(TsConditionalType(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsInferType => {
            walk_ts_infer_type(Key::new(TsInferType(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsTypeOperator => {
            walk_ts_type_operator(Key::new(TsTypeOperator(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsParenthesizedType => {
            walk_ts_parenthesized_type(
                Key::new(TsParenthesizedType(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsFunctionType => {
            walk_ts_function_type(Key::new(TsFunctionType(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsConstructorType => {
            walk_ts_constructor_type(
                Key::new(TsConstructorType(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsTypePredicate => {
            walk_ts_type_predicate(
                Key::new(TsTypePredicate(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsTypeLiteral => {
            walk_ts_type_literal(Key::new(TsTypeLiteral(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsMappedType => {
            walk_ts_mapped_type(Key::new(TsMappedType(node.raw.node_id())), traverser, ctx);
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_ts_type_name<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsTypeName>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::IdentifierReference => {
            walk_identifier_reference(
                Key::new(IdentifierReference(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsQualifiedName => {
            walk_ts_qualified_name(
                Key::new(TsQualifiedName(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_ts_qualified_name_left<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsQualifiedNameLeft>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::IdentifierReference => {
            walk_identifier_reference(
                Key::new(IdentifierReference(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::IdentifierName => {
            walk_identifier_name(Key::new(IdentifierName(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::BindingIdentifier => {
            walk_binding_identifier(
                Key::new(BindingIdentifier(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::ThisExpression => {
            walk_this_expression(Key::new(ThisExpression(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsQualifiedName => {
            walk_ts_qualified_name(
                Key::new(TsQualifiedName(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_ts_import_type_qualifier<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsImportTypeQualifier>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::IdentifierName => {
            walk_identifier_name(Key::new(IdentifierName(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsQualifiedName => {
            walk_ts_qualified_name(
                Key::new(TsQualifiedName(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_ts_type_query_expr_name<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsTypeQueryExprName>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::IdentifierReference | NodeKind::TsQualifiedName => {
            traverser.enter_ts_type_name(Key::new(TsTypeName(node.raw.node_id())), ctx);
            walk_ts_type_name(Key::new(TsTypeName(node.raw.node_id())), traverser, ctx);
            traverser.exit_ts_type_name(Key::new(TsTypeName(node.raw.node_id())), ctx);
        }
        NodeKind::ThisExpression => {
            walk_this_expression(Key::new(ThisExpression(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsImportType => {
            walk_ts_import_type(Key::new(TsImportType(node.raw.node_id())), traverser, ctx);
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_ts_literal<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsLiteral>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::StringLiteral => {
            walk_string_literal(Key::new(StringLiteral(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::NumericLiteral => {
            walk_numeric_literal(Key::new(NumericLiteral(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::BigIntLiteral => {
            walk_big_int_literal(Key::new(BigIntLiteral(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::BooleanLiteral => {
            walk_boolean_literal(Key::new(BooleanLiteral(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TemplateLiteral => {
            walk_template_literal(
                Key::new(TemplateLiteral(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::UnaryExpression => {
            walk_unary_expression(
                Key::new(UnaryExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_ts_tuple_element<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsTupleElement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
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
            traverser.enter_ts_type(Key::new(TsType(node.raw.node_id())), ctx);
            walk_ts_type(Key::new(TsType(node.raw.node_id())), traverser, ctx);
            traverser.exit_ts_type(Key::new(TsType(node.raw.node_id())), ctx);
        }
        NodeKind::TsNamedTupleMember => {
            walk_ts_named_tuple_member(
                Key::new(TsNamedTupleMember(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_ts_type_element<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsTypeElement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::TsPropertySignature => {
            walk_ts_property_signature(
                Key::new(TsPropertySignature(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsMethodSignature => {
            walk_ts_method_signature(
                Key::new(TsMethodSignature(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsCallSignatureDeclaration => {
            walk_ts_call_signature_declaration(
                Key::new(TsCallSignatureDeclaration(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsConstructSignatureDeclaration => {
            walk_ts_construct_signature_declaration(
                Key::new(TsConstructSignatureDeclaration(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::TsIndexSignature => {
            walk_ts_index_signature(
                Key::new(TsIndexSignature(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_ts_type_predicate_name<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsTypePredicateName>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::IdentifierName => {
            walk_identifier_name(Key::new(IdentifierName(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsThisType => {
            walk_ts_this_type(Key::new(TsThisType(node.raw.node_id())), traverser, ctx);
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_ts_enum_member_name<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsEnumMemberName>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::IdentifierName => {
            walk_identifier_name(Key::new(IdentifierName(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::StringLiteral => {
            walk_string_literal(Key::new(StringLiteral(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TemplateLiteral => {
            walk_template_literal(
                Key::new(TemplateLiteral(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_ts_module_name<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsModuleName>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::BindingIdentifier => {
            walk_binding_identifier(
                Key::new(BindingIdentifier(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::StringLiteral => {
            walk_string_literal(Key::new(StringLiteral(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsQualifiedName => {
            walk_ts_qualified_name(
                Key::new(TsQualifiedName(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_ts_module_body<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsModuleBody>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::TsModuleBlock => {
            walk_ts_module_block(Key::new(TsModuleBlock(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::TsModuleDeclaration => {
            walk_ts_module_declaration(
                Key::new(TsModuleDeclaration(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_ts_module_reference<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsModuleReference>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::IdentifierReference | NodeKind::TsQualifiedName => {
            traverser.enter_ts_type_name(Key::new(TsTypeName(node.raw.node_id())), ctx);
            walk_ts_type_name(Key::new(TsTypeName(node.raw.node_id())), traverser, ctx);
            traverser.exit_ts_type_name(Key::new(TsTypeName(node.raw.node_id())), ctx);
        }
        NodeKind::TsExternalModuleReference => {
            walk_ts_external_module_reference(
                Key::new(TsExternalModuleReference(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_ts_function<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsFunction>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_function(node, ctx);
    let child = node.id(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_binding_identifier(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.type_parameters(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter_declaration(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.this_param(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_this_parameter(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.params(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_formal_parameters(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.return_type(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_annotation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_function(node, ctx);
}
#[inline]
fn walk_ts_method_definition<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsMethodDefinition>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_method_definition(node, ctx);
    let child = node.decorators(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_decorator(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.key(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_property_key(child, ctx);
        walk_property_key(child, traverser, ctx);
        traverser.exit_property_key(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.value(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_ts_function(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_method_definition(node, ctx);
}
#[inline]
fn walk_ts_type_annotation<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsTypeAnnotation>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    if !T::VISIT_TS_TYPES {
        return;
    }
    traverser.enter_ts_type_annotation(node, ctx);
    let child = node.type_annotation(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_type(child, ctx);
        walk_ts_type(child, traverser, ctx);
        traverser.exit_ts_type(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_type_annotation(node, ctx);
}
#[inline]
fn walk_ts_any_keyword<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsAnyKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_any_keyword(node, ctx);
    traverser.exit_ts_any_keyword(node, ctx);
}
#[inline]
fn walk_ts_unknown_keyword<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsUnknownKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_unknown_keyword(node, ctx);
    traverser.exit_ts_unknown_keyword(node, ctx);
}
#[inline]
fn walk_ts_never_keyword<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsNeverKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_never_keyword(node, ctx);
    traverser.exit_ts_never_keyword(node, ctx);
}
#[inline]
fn walk_ts_void_keyword<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsVoidKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_void_keyword(node, ctx);
    traverser.exit_ts_void_keyword(node, ctx);
}
#[inline]
fn walk_ts_null_keyword<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsNullKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_null_keyword(node, ctx);
    traverser.exit_ts_null_keyword(node, ctx);
}
#[inline]
fn walk_ts_undefined_keyword<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsUndefinedKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_undefined_keyword(node, ctx);
    traverser.exit_ts_undefined_keyword(node, ctx);
}
#[inline]
fn walk_ts_string_keyword<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsStringKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_string_keyword(node, ctx);
    traverser.exit_ts_string_keyword(node, ctx);
}
#[inline]
fn walk_ts_number_keyword<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsNumberKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_number_keyword(node, ctx);
    traverser.exit_ts_number_keyword(node, ctx);
}
#[inline]
fn walk_ts_big_int_keyword<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsBigIntKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_big_int_keyword(node, ctx);
    traverser.exit_ts_big_int_keyword(node, ctx);
}
#[inline]
fn walk_ts_boolean_keyword<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsBooleanKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_boolean_keyword(node, ctx);
    traverser.exit_ts_boolean_keyword(node, ctx);
}
#[inline]
fn walk_ts_symbol_keyword<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsSymbolKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_symbol_keyword(node, ctx);
    traverser.exit_ts_symbol_keyword(node, ctx);
}
#[inline]
fn walk_ts_object_keyword<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsObjectKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_object_keyword(node, ctx);
    traverser.exit_ts_object_keyword(node, ctx);
}
#[inline]
fn walk_ts_intrinsic_keyword<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsIntrinsicKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_intrinsic_keyword(node, ctx);
    traverser.exit_ts_intrinsic_keyword(node, ctx);
}
#[inline]
fn walk_ts_this_type<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsThisType>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_this_type(node, ctx);
    traverser.exit_ts_this_type(node, ctx);
}
#[inline]
fn walk_ts_type_reference<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsTypeReference>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_type_reference(node, ctx);
    let child = node.type_name(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_type_name(child, ctx);
        walk_ts_type_name(child, traverser, ctx);
        traverser.exit_ts_type_name(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.type_arguments(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter_instantiation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_type_reference(node, ctx);
}
#[inline]
fn walk_ts_qualified_name<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsQualifiedName>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_qualified_name(node, ctx);
    let child = node.left(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_qualified_name_left(child, ctx);
        walk_ts_qualified_name_left(child, traverser, ctx);
        traverser.exit_ts_qualified_name_left(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.right(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_identifier_name(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_qualified_name(node, ctx);
}
#[inline]
fn walk_ts_type_query<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsTypeQuery>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_type_query(node, ctx);
    let child = node.expr_name(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_type_query_expr_name(child, ctx);
        walk_ts_type_query_expr_name(child, traverser, ctx);
        traverser.exit_ts_type_query_expr_name(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.type_arguments(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter_instantiation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_type_query(node, ctx);
}
#[inline]
fn walk_ts_import_type<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsImportType>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_import_type(node, ctx);
    let child = node.source(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_string_literal(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.options(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_expr(child, ctx);
            walk_expr(child, traverser, ctx);
            traverser.exit_expr(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.qualifier(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_import_type_qualifier(child, ctx);
            walk_ts_import_type_qualifier(child, traverser, ctx);
            traverser.exit_ts_import_type_qualifier(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.type_arguments(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter_instantiation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_import_type(node, ctx);
}
#[inline]
fn walk_ts_type_parameter<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsTypeParameter>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_type_parameter(node, ctx);
    let child = node.name(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_binding_identifier(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.constraint(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_type(child, ctx);
            walk_ts_type(child, traverser, ctx);
            traverser.exit_ts_type(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.default(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_type(child, ctx);
            walk_ts_type(child, traverser, ctx);
            traverser.exit_ts_type(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_type_parameter(node, ctx);
}
#[inline]
fn walk_ts_type_parameter_declaration<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsTypeParameterDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    if !T::VISIT_TS_TYPES {
        return;
    }
    traverser.enter_ts_type_parameter_declaration(node, ctx);
    let child = node.params(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_type_parameter_declaration(node, ctx);
}
#[inline]
fn walk_ts_type_parameter_instantiation<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsTypeParameterInstantiation>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    if !T::VISIT_TS_TYPES {
        return;
    }
    traverser.enter_ts_type_parameter_instantiation(node, ctx);
    let child = node.params(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_type(child, ctx);
            walk_ts_type(child, traverser, ctx);
            traverser.exit_ts_type(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_type_parameter_instantiation(node, ctx);
}
#[inline]
fn walk_ts_literal_type<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsLiteralType>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_literal_type(node, ctx);
    let child = node.literal(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_literal(child, ctx);
        walk_ts_literal(child, traverser, ctx);
        traverser.exit_ts_literal(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_literal_type(node, ctx);
}
#[inline]
fn walk_ts_template_literal_type<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsTemplateLiteralType>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_template_literal_type(node, ctx);
    let child = node.quasis(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_template_element(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.types(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_type(child, ctx);
            walk_ts_type(child, traverser, ctx);
            traverser.exit_ts_type(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_template_literal_type(node, ctx);
}
#[inline]
fn walk_ts_array_type<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsArrayType>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_array_type(node, ctx);
    let child = node.element_type(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_type(child, ctx);
        walk_ts_type(child, traverser, ctx);
        traverser.exit_ts_type(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_array_type(node, ctx);
}
#[inline]
fn walk_ts_indexed_access_type<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsIndexedAccessType>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_indexed_access_type(node, ctx);
    let child = node.object_type(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_type(child, ctx);
        walk_ts_type(child, traverser, ctx);
        traverser.exit_ts_type(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.index_type(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_type(child, ctx);
        walk_ts_type(child, traverser, ctx);
        traverser.exit_ts_type(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_indexed_access_type(node, ctx);
}
#[inline]
fn walk_ts_tuple_type<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsTupleType>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_tuple_type(node, ctx);
    let child = node.element_types(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_tuple_element(child, ctx);
            walk_ts_tuple_element(child, traverser, ctx);
            traverser.exit_ts_tuple_element(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_tuple_type(node, ctx);
}
#[inline]
fn walk_ts_named_tuple_member<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsNamedTupleMember>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_named_tuple_member(node, ctx);
    let child = node.label(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_identifier_name(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.element_type(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_type(child, ctx);
        walk_ts_type(child, traverser, ctx);
        traverser.exit_ts_type(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_named_tuple_member(node, ctx);
}
#[inline]
fn walk_ts_optional_type<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsOptionalType>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_optional_type(node, ctx);
    let child = node.type_annotation(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_type(child, ctx);
        walk_ts_type(child, traverser, ctx);
        traverser.exit_ts_type(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_optional_type(node, ctx);
}
#[inline]
fn walk_ts_rest_type<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsRestType>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_rest_type(node, ctx);
    let child = node.type_annotation(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_tuple_element(child, ctx);
        walk_ts_tuple_element(child, traverser, ctx);
        traverser.exit_ts_tuple_element(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_rest_type(node, ctx);
}
#[inline]
fn walk_ts_js_doc_nullable_type<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsJsDocNullableType>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_js_doc_nullable_type(node, ctx);
    let child = node.type_annotation(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_type(child, ctx);
        walk_ts_type(child, traverser, ctx);
        traverser.exit_ts_type(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_js_doc_nullable_type(node, ctx);
}
#[inline]
fn walk_ts_js_doc_non_nullable_type<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsJsDocNonNullableType>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_js_doc_non_nullable_type(node, ctx);
    let child = node.type_annotation(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_type(child, ctx);
        walk_ts_type(child, traverser, ctx);
        traverser.exit_ts_type(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_js_doc_non_nullable_type(node, ctx);
}
#[inline]
fn walk_ts_js_doc_unknown_type<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsJsDocUnknownType>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_js_doc_unknown_type(node, ctx);
    traverser.exit_ts_js_doc_unknown_type(node, ctx);
}
#[inline]
fn walk_ts_union_type<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsUnionType>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_union_type(node, ctx);
    let child = node.types(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_type(child, ctx);
            walk_ts_type(child, traverser, ctx);
            traverser.exit_ts_type(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_union_type(node, ctx);
}
#[inline]
fn walk_ts_intersection_type<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsIntersectionType>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_intersection_type(node, ctx);
    let child = node.types(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_type(child, ctx);
            walk_ts_type(child, traverser, ctx);
            traverser.exit_ts_type(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_intersection_type(node, ctx);
}
#[inline]
fn walk_ts_conditional_type<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsConditionalType>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_conditional_type(node, ctx);
    let child = node.check_type(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_type(child, ctx);
        walk_ts_type(child, traverser, ctx);
        traverser.exit_ts_type(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.extends_type(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_type(child, ctx);
        walk_ts_type(child, traverser, ctx);
        traverser.exit_ts_type(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.true_type(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_type(child, ctx);
        walk_ts_type(child, traverser, ctx);
        traverser.exit_ts_type(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.false_type(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_type(child, ctx);
        walk_ts_type(child, traverser, ctx);
        traverser.exit_ts_type(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_conditional_type(node, ctx);
}
#[inline]
fn walk_ts_infer_type<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsInferType>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_infer_type(node, ctx);
    let child = node.type_parameter(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_ts_type_parameter(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_infer_type(node, ctx);
}
#[inline]
fn walk_ts_type_operator<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsTypeOperator>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_type_operator(node, ctx);
    let child = node.type_annotation(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_type(child, ctx);
        walk_ts_type(child, traverser, ctx);
        traverser.exit_ts_type(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_type_operator(node, ctx);
}
#[inline]
fn walk_ts_parenthesized_type<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsParenthesizedType>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_parenthesized_type(node, ctx);
    let child = node.type_annotation(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_type(child, ctx);
        walk_ts_type(child, traverser, ctx);
        traverser.exit_ts_type(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_parenthesized_type(node, ctx);
}
#[inline]
fn walk_ts_function_type<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsFunctionType>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_function_type(node, ctx);
    let child = node.type_parameters(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter_declaration(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.this_param(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_this_parameter(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.params(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_formal_parameters(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.return_type(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_ts_type_annotation(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_function_type(node, ctx);
}
#[inline]
fn walk_ts_constructor_type<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsConstructorType>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_constructor_type(node, ctx);
    let child = node.type_parameters(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter_declaration(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.params(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_formal_parameters(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.return_type(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_ts_type_annotation(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_constructor_type(node, ctx);
}
#[inline]
fn walk_ts_type_predicate<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsTypePredicate>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_type_predicate(node, ctx);
    let child = node.parameter_name(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_type_predicate_name(child, ctx);
        walk_ts_type_predicate_name(child, traverser, ctx);
        traverser.exit_ts_type_predicate_name(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.type_annotation(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_annotation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_type_predicate(node, ctx);
}
#[inline]
fn walk_ts_type_literal<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsTypeLiteral>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_type_literal(node, ctx);
    let child = node.members(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_type_element(child, ctx);
            walk_ts_type_element(child, traverser, ctx);
            traverser.exit_ts_type_element(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_type_literal(node, ctx);
}
#[inline]
fn walk_ts_mapped_type<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsMappedType>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_mapped_type(node, ctx);
    let child = node.key(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_binding_identifier(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.constraint(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_type(child, ctx);
        walk_ts_type(child, traverser, ctx);
        traverser.exit_ts_type(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.name_type(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_type(child, ctx);
            walk_ts_type(child, traverser, ctx);
            traverser.exit_ts_type(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.type_annotation(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_type(child, ctx);
            walk_ts_type(child, traverser, ctx);
            traverser.exit_ts_type(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_mapped_type(node, ctx);
}
#[inline]
fn walk_ts_property_signature<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsPropertySignature>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_property_signature(node, ctx);
    let child = node.key(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_property_key(child, ctx);
        walk_property_key(child, traverser, ctx);
        traverser.exit_property_key(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.type_annotation(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_annotation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_property_signature(node, ctx);
}
#[inline]
fn walk_ts_method_signature<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsMethodSignature>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_method_signature(node, ctx);
    let child = node.key(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_property_key(child, ctx);
        walk_property_key(child, traverser, ctx);
        traverser.exit_property_key(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.type_parameters(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter_declaration(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.this_param(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_this_parameter(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.params(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_formal_parameters(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.return_type(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_annotation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_method_signature(node, ctx);
}
#[inline]
fn walk_ts_call_signature_declaration<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsCallSignatureDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_call_signature_declaration(node, ctx);
    let child = node.type_parameters(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter_declaration(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.this_param(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_this_parameter(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.params(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_formal_parameters(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.return_type(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_annotation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_call_signature_declaration(node, ctx);
}
#[inline]
fn walk_ts_construct_signature_declaration<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsConstructSignatureDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_construct_signature_declaration(node, ctx);
    let child = node.type_parameters(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter_declaration(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.params(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_formal_parameters(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.return_type(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_annotation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_construct_signature_declaration(node, ctx);
}
#[inline]
fn walk_ts_index_signature<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsIndexSignature>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    if !T::VISIT_TS_TYPES {
        return;
    }
    traverser.enter_ts_index_signature(node, ctx);
    let child = node.parameters(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_index_signature_parameter(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.type_annotation(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_ts_type_annotation(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_index_signature(node, ctx);
}
#[inline]
fn walk_ts_type_alias_declaration<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsTypeAliasDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    if !T::VISIT_TS_TYPES {
        return;
    }
    traverser.enter_ts_type_alias_declaration(node, ctx);
    let child = node.id(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_binding_identifier(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.type_parameters(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter_declaration(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.type_annotation(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_type(child, ctx);
        walk_ts_type(child, traverser, ctx);
        traverser.exit_ts_type(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_type_alias_declaration(node, ctx);
}
#[inline]
fn walk_ts_interface_declaration<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsInterfaceDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    if !T::VISIT_TS_TYPES {
        return;
    }
    traverser.enter_ts_interface_declaration(node, ctx);
    let child = node.id(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_binding_identifier(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.type_parameters(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter_declaration(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.extends(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_interface_heritage(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.body(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_ts_interface_body(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_interface_declaration(node, ctx);
}
#[inline]
fn walk_ts_interface_body<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsInterfaceBody>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_interface_body(node, ctx);
    let child = node.body(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_type_element(child, ctx);
            walk_ts_type_element(child, traverser, ctx);
            traverser.exit_ts_type_element(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_interface_body(node, ctx);
}
#[inline]
fn walk_ts_interface_heritage<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsInterfaceHeritage>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_interface_heritage(node, ctx);
    let child = node.expression(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.type_arguments(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter_instantiation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_interface_heritage(node, ctx);
}
#[inline]
fn walk_ts_class_implements<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsClassImplements>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    if !T::VISIT_TS_TYPES {
        return;
    }
    traverser.enter_ts_class_implements(node, ctx);
    let child = node.expression(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.type_arguments(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter_instantiation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_class_implements(node, ctx);
}
#[inline]
fn walk_ts_enum_declaration<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsEnumDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_enum_declaration(node, ctx);
    let child = node.id(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_binding_identifier(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.body(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_ts_enum_body(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_enum_declaration(node, ctx);
}
#[inline]
fn walk_ts_enum_body<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsEnumBody>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_enum_body(node, ctx);
    let child = node.members(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_enum_member(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_enum_body(node, ctx);
}
#[inline]
fn walk_ts_enum_member<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsEnumMember>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_enum_member(node, ctx);
    let child = node.id(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_enum_member_name(child, ctx);
        walk_ts_enum_member_name(child, traverser, ctx);
        traverser.exit_ts_enum_member_name(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.initializer(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_expr(child, ctx);
            walk_expr(child, traverser, ctx);
            traverser.exit_expr(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_enum_member(node, ctx);
}
#[inline]
fn walk_ts_module_declaration<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsModuleDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_module_declaration(node, ctx);
    let child = node.id(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_module_name(child, ctx);
        walk_ts_module_name(child, traverser, ctx);
        traverser.exit_ts_module_name(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.attributes(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_literal(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.body(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_ts_module_body(child, ctx);
            walk_ts_module_body(child, traverser, ctx);
            traverser.exit_ts_module_body(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_module_declaration(node, ctx);
}
#[inline]
fn walk_ts_module_block<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsModuleBlock>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_module_block(node, ctx);
    let child = node.directives(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_directive(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.body(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_stmt(child, ctx);
            walk_stmt(child, traverser, ctx);
            traverser.exit_stmt(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_module_block(node, ctx);
}
#[inline]
fn walk_ts_global_declaration<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsGlobalDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    if !T::VISIT_TS_TYPES {
        return;
    }
    traverser.enter_ts_global_declaration(node, ctx);
    let child = node.id(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_identifier_name(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.body(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_ts_module_block(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_global_declaration(node, ctx);
}
#[inline]
fn walk_ts_parameter_property<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsParameterProperty>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_parameter_property(node, ctx);
    let child = node.decorators(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_decorator(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.parameter(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_formal_parameter(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_parameter_property(node, ctx);
}
#[inline]
fn walk_ts_this_parameter<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsThisParameter>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    if !T::VISIT_TS_TYPES {
        return;
    }
    traverser.enter_ts_this_parameter(node, ctx);
    let child = node.type_annotation(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_annotation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_ts_this_parameter(node, ctx);
}
#[inline]
fn walk_ts_as_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsAsExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_as_expression(node, ctx);
    let child = node.expression(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.type_annotation(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_type(child, ctx);
        walk_ts_type(child, traverser, ctx);
        traverser.exit_ts_type(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_as_expression(node, ctx);
}
#[inline]
fn walk_ts_satisfies_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsSatisfiesExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_satisfies_expression(node, ctx);
    let child = node.expression(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.type_annotation(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_type(child, ctx);
        walk_ts_type(child, traverser, ctx);
        traverser.exit_ts_type(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_satisfies_expression(node, ctx);
}
#[inline]
fn walk_ts_type_assertion<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsTypeAssertion>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_type_assertion(node, ctx);
    let child = node.type_annotation(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_type(child, ctx);
        walk_ts_type(child, traverser, ctx);
        traverser.exit_ts_type(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.expression(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_type_assertion(node, ctx);
}
#[inline]
fn walk_ts_non_null_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsNonNullExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_non_null_expression(node, ctx);
    let child = node.expression(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_non_null_expression(node, ctx);
}
#[inline]
fn walk_ts_instantiation_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsInstantiationExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_instantiation_expression(node, ctx);
    let child = node.expression(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.type_arguments(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_ts_type_parameter_instantiation(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_instantiation_expression(node, ctx);
}
#[inline]
fn walk_ts_export_assignment<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsExportAssignment>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_export_assignment(node, ctx);
    let child = node.expression(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_export_assignment(node, ctx);
}
#[inline]
fn walk_ts_namespace_export_declaration<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsNamespaceExportDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    if !T::VISIT_TS_TYPES {
        return;
    }
    traverser.enter_ts_namespace_export_declaration(node, ctx);
    let child = node.id(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_identifier_name(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_namespace_export_declaration(node, ctx);
}
#[inline]
fn walk_ts_import_equals_declaration<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsImportEqualsDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_import_equals_declaration(node, ctx);
    let child = node.id(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_binding_identifier(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.module_reference(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_ts_module_reference(child, ctx);
        walk_ts_module_reference(child, traverser, ctx);
        traverser.exit_ts_module_reference(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_import_equals_declaration(node, ctx);
}
#[inline]
fn walk_ts_external_module_reference<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsExternalModuleReference>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_external_module_reference(node, ctx);
    let child = node.expression(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_string_literal(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_external_module_reference(node, ctx);
}
#[inline]
fn walk_ts_index_signature_parameter<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, TsIndexSignatureParameter>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_ts_index_signature_parameter(node, ctx);
    let child = node.name(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_binding_identifier(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.type_annotation(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_ts_type_annotation(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_ts_index_signature_parameter(node, ctx);
}
#[inline]
fn walk_jsx_element_name<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, JsxElementName>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::JsxIdentifier => {
            walk_jsx_identifier(Key::new(JsxIdentifier(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::JsxNamespacedName => {
            walk_jsx_namespaced_name(
                Key::new(JsxNamespacedName(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::JsxMemberExpression => {
            walk_jsx_member_expression(
                Key::new(JsxMemberExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_jsx_member_expression_object<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, JsxMemberExpressionObject>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::JsxIdentifier => {
            walk_jsx_identifier(Key::new(JsxIdentifier(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::JsxMemberExpression => {
            walk_jsx_member_expression(
                Key::new(JsxMemberExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_jsx_attribute_name<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, JsxAttributeName>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::JsxIdentifier => {
            walk_jsx_identifier(Key::new(JsxIdentifier(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::JsxNamespacedName => {
            walk_jsx_namespaced_name(
                Key::new(JsxNamespacedName(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_jsx_attribute_item<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, JsxAttributeItem>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::JsxAttribute => {
            walk_jsx_attribute(Key::new(JsxAttribute(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::JsxSpreadAttribute => {
            walk_jsx_spread_attribute(
                Key::new(JsxSpreadAttribute(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_jsx_attribute_value<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, JsxAttributeValue>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::StringLiteral => {
            walk_string_literal(Key::new(StringLiteral(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::JsxExpressionContainer => {
            walk_jsx_expression_container(
                Key::new(JsxExpressionContainer(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::JsxElement => {
            walk_jsx_element(Key::new(JsxElement(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::JsxFragment => {
            walk_jsx_fragment(Key::new(JsxFragment(node.raw.node_id())), traverser, ctx);
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_jsx_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, JsxExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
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
            traverser.enter_expr(Key::new(Expr(node.raw.node_id())), ctx);
            walk_expr(Key::new(Expr(node.raw.node_id())), traverser, ctx);
            traverser.exit_expr(Key::new(Expr(node.raw.node_id())), ctx);
        }
        NodeKind::JsxEmptyExpression => {
            walk_jsx_empty_expression(
                Key::new(JsxEmptyExpression(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_jsx_child<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, JsxChild>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    let kind = ctx.ast.node_kind(node.node_id());
    match kind {
        NodeKind::JsxText => {
            walk_jsx_text(Key::new(JsxText(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::JsxExpressionContainer => {
            walk_jsx_expression_container(
                Key::new(JsxExpressionContainer(node.raw.node_id())),
                traverser,
                ctx,
            );
        }
        NodeKind::JsxSpreadChild => {
            walk_jsx_spread_child(Key::new(JsxSpreadChild(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::JsxElement => {
            walk_jsx_element(Key::new(JsxElement(node.raw.node_id())), traverser, ctx);
        }
        NodeKind::JsxFragment => {
            walk_jsx_fragment(Key::new(JsxFragment(node.raw.node_id())), traverser, ctx);
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    }
}
#[inline]
fn walk_jsx_element<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, JsxElement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_jsx_element(node, ctx);
    let child = node.opening_element(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_jsx_opening_element(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.children(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_jsx_child(child, ctx);
            walk_jsx_child(child, traverser, ctx);
            traverser.exit_jsx_child(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.closing_element(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_jsx_closing_element(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_jsx_element(node, ctx);
}
#[inline]
fn walk_jsx_opening_element<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, JsxOpeningElement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_jsx_opening_element(node, ctx);
    let child = node.name(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_jsx_element_name(child, ctx);
        walk_jsx_element_name(child, traverser, ctx);
        traverser.exit_jsx_element_name(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.type_arguments(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            walk_ts_type_parameter_instantiation(child, traverser, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.attributes(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_jsx_attribute_item(child, ctx);
            walk_jsx_attribute_item(child, traverser, ctx);
            traverser.exit_jsx_attribute_item(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_jsx_opening_element(node, ctx);
}
#[inline]
fn walk_jsx_closing_element<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, JsxClosingElement>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_jsx_closing_element(node, ctx);
    let child = node.name(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_jsx_element_name(child, ctx);
        walk_jsx_element_name(child, traverser, ctx);
        traverser.exit_jsx_element_name(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_jsx_closing_element(node, ctx);
}
#[inline]
fn walk_jsx_fragment<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, JsxFragment>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_jsx_fragment(node, ctx);
    let child = node.opening_fragment(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_jsx_opening_fragment(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.children(ctx.ast);
    for child_idx in child.iter() {
        let child = ctx.ast.get_node_in_sub_range(child_idx);
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_jsx_child(child, ctx);
            walk_jsx_child(child, traverser, ctx);
            traverser.exit_jsx_child(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    let child = node.closing_fragment(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_jsx_closing_fragment(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_jsx_fragment(node, ctx);
}
#[inline]
fn walk_jsx_opening_fragment<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, JsxOpeningFragment>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_jsx_opening_fragment(node, ctx);
    traverser.exit_jsx_opening_fragment(node, ctx);
}
#[inline]
fn walk_jsx_closing_fragment<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, JsxClosingFragment>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_jsx_closing_fragment(node, ctx);
    traverser.exit_jsx_closing_fragment(node, ctx);
}
#[inline]
fn walk_jsx_identifier<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, JsxIdentifier>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_jsx_identifier(node, ctx);
    traverser.exit_jsx_identifier(node, ctx);
}
#[inline]
fn walk_jsx_namespaced_name<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, JsxNamespacedName>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_jsx_namespaced_name(node, ctx);
    let child = node.namespace(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_jsx_identifier(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.name(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_jsx_identifier(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_jsx_namespaced_name(node, ctx);
}
#[inline]
fn walk_jsx_member_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, JsxMemberExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_jsx_member_expression(node, ctx);
    let child = node.object(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_jsx_member_expression_object(child, ctx);
        walk_jsx_member_expression_object(child, traverser, ctx);
        traverser.exit_jsx_member_expression_object(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.property(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        walk_jsx_identifier(child, traverser, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_jsx_member_expression(node, ctx);
}
#[inline]
fn walk_jsx_attribute<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, JsxAttribute>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_jsx_attribute(node, ctx);
    let child = node.name(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_jsx_attribute_name(child, ctx);
        walk_jsx_attribute_name(child, traverser, ctx);
        traverser.exit_jsx_attribute_name(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    let child = node.value(ctx.ast);
    if let Some(child) = child {
        {
            let node_id = (child).node_id();
            traverser.enter_node(node_id, ctx);
            traverser.enter_jsx_attribute_value(child, ctx);
            walk_jsx_attribute_value(child, traverser, ctx);
            traverser.exit_jsx_attribute_value(child, ctx);
            traverser.exit_node(node_id, ctx);
        }
    }
    traverser.exit_jsx_attribute(node, ctx);
}
#[inline]
fn walk_jsx_spread_attribute<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, JsxSpreadAttribute>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_jsx_spread_attribute(node, ctx);
    let child = node.argument(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_jsx_spread_attribute(node, ctx);
}
#[inline]
fn walk_jsx_expression_container<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, JsxExpressionContainer>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_jsx_expression_container(node, ctx);
    let child = node.expression(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_jsx_expression(child, ctx);
        walk_jsx_expression(child, traverser, ctx);
        traverser.exit_jsx_expression(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_jsx_expression_container(node, ctx);
}
#[inline]
fn walk_jsx_empty_expression<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, JsxEmptyExpression>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_jsx_empty_expression(node, ctx);
    traverser.exit_jsx_empty_expression(node, ctx);
}
#[inline]
fn walk_jsx_text<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, JsxText>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_jsx_text(node, ctx);
    traverser.exit_jsx_text(node, ctx);
}
#[inline]
fn walk_jsx_spread_child<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
    node: Key<'id, JsxSpreadChild>,
    traverser: &mut T,
    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
) {
    traverser.enter_jsx_spread_child(node, ctx);
    let child = node.expression(ctx.ast);
    {
        let node_id = (child).node_id();
        traverser.enter_node(node_id, ctx);
        traverser.enter_expr(child, ctx);
        walk_expr(child, traverser, ctx);
        traverser.exit_expr(child, ctx);
        traverser.exit_node(node_id, ctx);
    }
    traverser.exit_jsx_spread_child(node, ctx);
}
/// Mutable enter/exit traversal over a safely branded AST with parent-applied replacements.
pub trait TraverseMut<'a, 'id, State = ()> {
    /// Whether traversal enters pure TypeScript type subtrees.
    const VISIT_TS_TYPES: bool = true;
    #[inline]
    fn enter_node(&mut self, node: Key<'id, NodeId>, ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>) {
    }
    #[inline]
    fn exit_node(&mut self, node: Key<'id, NodeId>, ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>) {}
    #[inline]
    fn enter_program(
        &mut self,
        node: Key<'id, Program>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, Program>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_program(
        &mut self,
        node: Key<'id, Program>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, Program>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_stmt(
        &mut self,
        node: Key<'id, Stmt>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, Stmt>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_stmt(
        &mut self,
        node: Key<'id, Stmt>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, Stmt>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_decl(
        &mut self,
        node: Key<'id, Decl>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, Decl>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_decl(
        &mut self,
        node: Key<'id, Decl>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, Decl>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_expr(
        &mut self,
        node: Key<'id, Expr>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, Expr>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_expr(
        &mut self,
        node: Key<'id, Expr>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, Expr>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_binding_pattern(
        &mut self,
        node: Key<'id, BindingPattern>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, BindingPattern>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_binding_pattern(
        &mut self,
        node: Key<'id, BindingPattern>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, BindingPattern>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_assignment_target(
        &mut self,
        node: Key<'id, AssignmentTarget>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, AssignmentTarget>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_assignment_target(
        &mut self,
        node: Key<'id, AssignmentTarget>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, AssignmentTarget>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_simple_assignment_target(
        &mut self,
        node: Key<'id, SimpleAssignmentTarget>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, SimpleAssignmentTarget>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_simple_assignment_target(
        &mut self,
        node: Key<'id, SimpleAssignmentTarget>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, SimpleAssignmentTarget>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_property_key(
        &mut self,
        node: Key<'id, PropertyKey>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, PropertyKey>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_property_key(
        &mut self,
        node: Key<'id, PropertyKey>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, PropertyKey>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_module_export_name(
        &mut self,
        node: Key<'id, ModuleExportName>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ModuleExportName>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_module_export_name(
        &mut self,
        node: Key<'id, ModuleExportName>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ModuleExportName>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_argument(
        &mut self,
        node: Key<'id, Argument>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, Argument>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_argument(
        &mut self,
        node: Key<'id, Argument>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, Argument>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_object_property_kind(
        &mut self,
        node: Key<'id, ObjectPropertyKind>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ObjectPropertyKind>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_object_property_kind(
        &mut self,
        node: Key<'id, ObjectPropertyKind>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ObjectPropertyKind>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_for_statement_init(
        &mut self,
        node: Key<'id, ForStatementInit>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ForStatementInit>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_for_statement_init(
        &mut self,
        node: Key<'id, ForStatementInit>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ForStatementInit>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_for_statement_left(
        &mut self,
        node: Key<'id, ForStatementLeft>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ForStatementLeft>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_for_statement_left(
        &mut self,
        node: Key<'id, ForStatementLeft>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ForStatementLeft>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_arrow_function_body(
        &mut self,
        node: Key<'id, ArrowFunctionBody>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ArrowFunctionBody>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_arrow_function_body(
        &mut self,
        node: Key<'id, ArrowFunctionBody>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ArrowFunctionBody>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_formal_parameter_item(
        &mut self,
        node: Key<'id, FormalParameterItem>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, FormalParameterItem>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_formal_parameter_item(
        &mut self,
        node: Key<'id, FormalParameterItem>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, FormalParameterItem>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_formal_parameter_pattern(
        &mut self,
        node: Key<'id, FormalParameterPattern>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, FormalParameterPattern>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_formal_parameter_pattern(
        &mut self,
        node: Key<'id, FormalParameterPattern>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, FormalParameterPattern>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_class_element(
        &mut self,
        node: Key<'id, ClassElement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ClassElement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_class_element(
        &mut self,
        node: Key<'id, ClassElement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ClassElement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_import_declaration_specifier(
        &mut self,
        node: Key<'id, ImportDeclarationSpecifier>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ImportDeclarationSpecifier>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_import_declaration_specifier(
        &mut self,
        node: Key<'id, ImportDeclarationSpecifier>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ImportDeclarationSpecifier>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_export_default_declaration_kind(
        &mut self,
        node: Key<'id, ExportDefaultDeclarationKind>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ExportDefaultDeclarationKind>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_export_default_declaration_kind(
        &mut self,
        node: Key<'id, ExportDefaultDeclarationKind>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ExportDefaultDeclarationKind>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_super(
        &mut self,
        node: Key<'id, Super>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, Super>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_super(
        &mut self,
        node: Key<'id, Super>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, Super>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_this_expression(
        &mut self,
        node: Key<'id, ThisExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ThisExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_this_expression(
        &mut self,
        node: Key<'id, ThisExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ThisExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_string_literal(
        &mut self,
        node: Key<'id, StringLiteral>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, StringLiteral>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_string_literal(
        &mut self,
        node: Key<'id, StringLiteral>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, StringLiteral>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_numeric_literal(
        &mut self,
        node: Key<'id, NumericLiteral>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, NumericLiteral>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_numeric_literal(
        &mut self,
        node: Key<'id, NumericLiteral>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, NumericLiteral>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_big_int_literal(
        &mut self,
        node: Key<'id, BigIntLiteral>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, BigIntLiteral>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_big_int_literal(
        &mut self,
        node: Key<'id, BigIntLiteral>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, BigIntLiteral>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_boolean_literal(
        &mut self,
        node: Key<'id, BooleanLiteral>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, BooleanLiteral>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_boolean_literal(
        &mut self,
        node: Key<'id, BooleanLiteral>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, BooleanLiteral>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_null_literal(
        &mut self,
        node: Key<'id, NullLiteral>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, NullLiteral>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_null_literal(
        &mut self,
        node: Key<'id, NullLiteral>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, NullLiteral>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_reg_exp_literal(
        &mut self,
        node: Key<'id, RegExpLiteral>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, RegExpLiteral>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_reg_exp_literal(
        &mut self,
        node: Key<'id, RegExpLiteral>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, RegExpLiteral>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_template_literal(
        &mut self,
        node: Key<'id, TemplateLiteral>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TemplateLiteral>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_template_literal(
        &mut self,
        node: Key<'id, TemplateLiteral>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TemplateLiteral>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_template_element(
        &mut self,
        node: Key<'id, TemplateElement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TemplateElement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_template_element(
        &mut self,
        node: Key<'id, TemplateElement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TemplateElement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_identifier_reference(
        &mut self,
        node: Key<'id, IdentifierReference>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, IdentifierReference>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_identifier_reference(
        &mut self,
        node: Key<'id, IdentifierReference>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, IdentifierReference>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_private_identifier(
        &mut self,
        node: Key<'id, PrivateIdentifier>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, PrivateIdentifier>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_private_identifier(
        &mut self,
        node: Key<'id, PrivateIdentifier>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, PrivateIdentifier>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_binding_identifier(
        &mut self,
        node: Key<'id, BindingIdentifier>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, BindingIdentifier>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_binding_identifier(
        &mut self,
        node: Key<'id, BindingIdentifier>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, BindingIdentifier>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_identifier_name(
        &mut self,
        node: Key<'id, IdentifierName>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, IdentifierName>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_identifier_name(
        &mut self,
        node: Key<'id, IdentifierName>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, IdentifierName>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_label_identifier(
        &mut self,
        node: Key<'id, LabelIdentifier>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, LabelIdentifier>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_label_identifier(
        &mut self,
        node: Key<'id, LabelIdentifier>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, LabelIdentifier>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_assignment_pattern(
        &mut self,
        node: Key<'id, AssignmentPattern>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, AssignmentPattern>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_assignment_pattern(
        &mut self,
        node: Key<'id, AssignmentPattern>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, AssignmentPattern>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_binding_rest_element(
        &mut self,
        node: Key<'id, BindingRestElement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, BindingRestElement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_binding_rest_element(
        &mut self,
        node: Key<'id, BindingRestElement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, BindingRestElement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_array_pattern(
        &mut self,
        node: Key<'id, ArrayPattern>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ArrayPattern>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_array_pattern(
        &mut self,
        node: Key<'id, ArrayPattern>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ArrayPattern>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_object_pattern(
        &mut self,
        node: Key<'id, ObjectPattern>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ObjectPattern>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_object_pattern(
        &mut self,
        node: Key<'id, ObjectPattern>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ObjectPattern>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_binding_property(
        &mut self,
        node: Key<'id, BindingProperty>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, BindingProperty>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_binding_property(
        &mut self,
        node: Key<'id, BindingProperty>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, BindingProperty>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_binary_expression(
        &mut self,
        node: Key<'id, BinaryExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, BinaryExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_binary_expression(
        &mut self,
        node: Key<'id, BinaryExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, BinaryExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_logical_expression(
        &mut self,
        node: Key<'id, LogicalExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, LogicalExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_logical_expression(
        &mut self,
        node: Key<'id, LogicalExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, LogicalExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_conditional_expression(
        &mut self,
        node: Key<'id, ConditionalExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ConditionalExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_conditional_expression(
        &mut self,
        node: Key<'id, ConditionalExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ConditionalExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_unary_expression(
        &mut self,
        node: Key<'id, UnaryExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, UnaryExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_unary_expression(
        &mut self,
        node: Key<'id, UnaryExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, UnaryExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_update_expression(
        &mut self,
        node: Key<'id, UpdateExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, UpdateExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_update_expression(
        &mut self,
        node: Key<'id, UpdateExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, UpdateExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_assignment_expression(
        &mut self,
        node: Key<'id, AssignmentExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, AssignmentExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_assignment_expression(
        &mut self,
        node: Key<'id, AssignmentExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, AssignmentExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_variable_declaration(
        &mut self,
        node: Key<'id, VariableDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, VariableDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_variable_declaration(
        &mut self,
        node: Key<'id, VariableDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, VariableDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_variable_declarator(
        &mut self,
        node: Key<'id, VariableDeclarator>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, VariableDeclarator>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_variable_declarator(
        &mut self,
        node: Key<'id, VariableDeclarator>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, VariableDeclarator>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_if_statement(
        &mut self,
        node: Key<'id, IfStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, IfStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_if_statement(
        &mut self,
        node: Key<'id, IfStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, IfStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_switch_statement(
        &mut self,
        node: Key<'id, SwitchStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, SwitchStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_switch_statement(
        &mut self,
        node: Key<'id, SwitchStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, SwitchStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_switch_case(
        &mut self,
        node: Key<'id, SwitchCase>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, SwitchCase>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_switch_case(
        &mut self,
        node: Key<'id, SwitchCase>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, SwitchCase>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_for_statement(
        &mut self,
        node: Key<'id, ForStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ForStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_for_statement(
        &mut self,
        node: Key<'id, ForStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ForStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_for_in_statement(
        &mut self,
        node: Key<'id, ForInStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ForInStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_for_in_statement(
        &mut self,
        node: Key<'id, ForInStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ForInStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_for_of_statement(
        &mut self,
        node: Key<'id, ForOfStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ForOfStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_for_of_statement(
        &mut self,
        node: Key<'id, ForOfStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ForOfStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_try_statement(
        &mut self,
        node: Key<'id, TryStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TryStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_try_statement(
        &mut self,
        node: Key<'id, TryStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TryStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_catch_clause(
        &mut self,
        node: Key<'id, CatchClause>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, CatchClause>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_catch_clause(
        &mut self,
        node: Key<'id, CatchClause>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, CatchClause>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_break_statement(
        &mut self,
        node: Key<'id, BreakStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, BreakStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_break_statement(
        &mut self,
        node: Key<'id, BreakStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, BreakStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_continue_statement(
        &mut self,
        node: Key<'id, ContinueStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ContinueStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_continue_statement(
        &mut self,
        node: Key<'id, ContinueStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ContinueStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_labeled_statement(
        &mut self,
        node: Key<'id, LabeledStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, LabeledStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_labeled_statement(
        &mut self,
        node: Key<'id, LabeledStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, LabeledStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_expression_statement(
        &mut self,
        node: Key<'id, ExpressionStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ExpressionStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_expression_statement(
        &mut self,
        node: Key<'id, ExpressionStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ExpressionStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_return_statement(
        &mut self,
        node: Key<'id, ReturnStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ReturnStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_return_statement(
        &mut self,
        node: Key<'id, ReturnStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ReturnStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_throw_statement(
        &mut self,
        node: Key<'id, ThrowStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ThrowStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_throw_statement(
        &mut self,
        node: Key<'id, ThrowStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ThrowStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_debugger_statement(
        &mut self,
        node: Key<'id, DebuggerStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, DebuggerStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_debugger_statement(
        &mut self,
        node: Key<'id, DebuggerStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, DebuggerStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_empty_statement(
        &mut self,
        node: Key<'id, EmptyStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, EmptyStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_empty_statement(
        &mut self,
        node: Key<'id, EmptyStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, EmptyStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_directive(
        &mut self,
        node: Key<'id, Directive>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, Directive>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_directive(
        &mut self,
        node: Key<'id, Directive>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, Directive>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_decorator(
        &mut self,
        node: Key<'id, Decorator>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, Decorator>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_decorator(
        &mut self,
        node: Key<'id, Decorator>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, Decorator>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_class(
        &mut self,
        node: Key<'id, Class>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, Class>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_class(
        &mut self,
        node: Key<'id, Class>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, Class>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_class_body(
        &mut self,
        node: Key<'id, ClassBody>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ClassBody>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_class_body(
        &mut self,
        node: Key<'id, ClassBody>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ClassBody>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_method_definition(
        &mut self,
        node: Key<'id, MethodDefinition>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, MethodDefinition>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_method_definition(
        &mut self,
        node: Key<'id, MethodDefinition>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, MethodDefinition>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_property_definition(
        &mut self,
        node: Key<'id, PropertyDefinition>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, PropertyDefinition>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_property_definition(
        &mut self,
        node: Key<'id, PropertyDefinition>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, PropertyDefinition>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_static_block(
        &mut self,
        node: Key<'id, StaticBlock>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, StaticBlock>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_static_block(
        &mut self,
        node: Key<'id, StaticBlock>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, StaticBlock>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_function(
        &mut self,
        node: Key<'id, Function>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, Function>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_function(
        &mut self,
        node: Key<'id, Function>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, Function>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_function_body(
        &mut self,
        node: Key<'id, FunctionBody>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, FunctionBody>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_function_body(
        &mut self,
        node: Key<'id, FunctionBody>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, FunctionBody>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_block_statement(
        &mut self,
        node: Key<'id, BlockStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, BlockStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_block_statement(
        &mut self,
        node: Key<'id, BlockStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, BlockStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_while_statement(
        &mut self,
        node: Key<'id, WhileStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, WhileStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_while_statement(
        &mut self,
        node: Key<'id, WhileStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, WhileStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_do_while_statement(
        &mut self,
        node: Key<'id, DoWhileStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, DoWhileStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_do_while_statement(
        &mut self,
        node: Key<'id, DoWhileStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, DoWhileStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_with_statement(
        &mut self,
        node: Key<'id, WithStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, WithStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_with_statement(
        &mut self,
        node: Key<'id, WithStatement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, WithStatement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_formal_parameters(
        &mut self,
        node: Key<'id, FormalParameters>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, FormalParameters>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_formal_parameters(
        &mut self,
        node: Key<'id, FormalParameters>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, FormalParameters>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_formal_parameter(
        &mut self,
        node: Key<'id, FormalParameter>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, FormalParameter>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_formal_parameter(
        &mut self,
        node: Key<'id, FormalParameter>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, FormalParameter>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_formal_parameter_rest(
        &mut self,
        node: Key<'id, FormalParameterRest>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, FormalParameterRest>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_formal_parameter_rest(
        &mut self,
        node: Key<'id, FormalParameterRest>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, FormalParameterRest>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_array_expression(
        &mut self,
        node: Key<'id, ArrayExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ArrayExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_array_expression(
        &mut self,
        node: Key<'id, ArrayExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ArrayExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_object_expression(
        &mut self,
        node: Key<'id, ObjectExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ObjectExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_object_expression(
        &mut self,
        node: Key<'id, ObjectExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ObjectExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_spread_element(
        &mut self,
        node: Key<'id, SpreadElement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, SpreadElement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_spread_element(
        &mut self,
        node: Key<'id, SpreadElement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, SpreadElement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_object_property(
        &mut self,
        node: Key<'id, ObjectProperty>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ObjectProperty>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_object_property(
        &mut self,
        node: Key<'id, ObjectProperty>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ObjectProperty>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_parenthesized_expression(
        &mut self,
        node: Key<'id, ParenthesizedExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ParenthesizedExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_parenthesized_expression(
        &mut self,
        node: Key<'id, ParenthesizedExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ParenthesizedExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_arrow_function_expression(
        &mut self,
        node: Key<'id, ArrowFunctionExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ArrowFunctionExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_arrow_function_expression(
        &mut self,
        node: Key<'id, ArrowFunctionExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ArrowFunctionExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_sequence_expression(
        &mut self,
        node: Key<'id, SequenceExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, SequenceExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_sequence_expression(
        &mut self,
        node: Key<'id, SequenceExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, SequenceExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_member_expression(
        &mut self,
        node: Key<'id, MemberExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, MemberExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_member_expression(
        &mut self,
        node: Key<'id, MemberExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, MemberExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_call_expression(
        &mut self,
        node: Key<'id, CallExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, CallExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_call_expression(
        &mut self,
        node: Key<'id, CallExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, CallExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_chain_expression(
        &mut self,
        node: Key<'id, ChainExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ChainExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_chain_expression(
        &mut self,
        node: Key<'id, ChainExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ChainExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_tagged_template_expression(
        &mut self,
        node: Key<'id, TaggedTemplateExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TaggedTemplateExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_tagged_template_expression(
        &mut self,
        node: Key<'id, TaggedTemplateExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TaggedTemplateExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_new_expression(
        &mut self,
        node: Key<'id, NewExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, NewExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_new_expression(
        &mut self,
        node: Key<'id, NewExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, NewExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_await_expression(
        &mut self,
        node: Key<'id, AwaitExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, AwaitExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_await_expression(
        &mut self,
        node: Key<'id, AwaitExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, AwaitExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_yield_expression(
        &mut self,
        node: Key<'id, YieldExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, YieldExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_yield_expression(
        &mut self,
        node: Key<'id, YieldExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, YieldExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_meta_property(
        &mut self,
        node: Key<'id, MetaProperty>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, MetaProperty>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_meta_property(
        &mut self,
        node: Key<'id, MetaProperty>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, MetaProperty>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_import_expression(
        &mut self,
        node: Key<'id, ImportExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ImportExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_import_expression(
        &mut self,
        node: Key<'id, ImportExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ImportExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_import_declaration(
        &mut self,
        node: Key<'id, ImportDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ImportDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_import_declaration(
        &mut self,
        node: Key<'id, ImportDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ImportDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_import_specifier(
        &mut self,
        node: Key<'id, ImportSpecifier>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ImportSpecifier>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_import_specifier(
        &mut self,
        node: Key<'id, ImportSpecifier>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ImportSpecifier>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_import_default_specifier(
        &mut self,
        node: Key<'id, ImportDefaultSpecifier>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ImportDefaultSpecifier>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_import_default_specifier(
        &mut self,
        node: Key<'id, ImportDefaultSpecifier>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ImportDefaultSpecifier>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_import_namespace_specifier(
        &mut self,
        node: Key<'id, ImportNamespaceSpecifier>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ImportNamespaceSpecifier>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_import_namespace_specifier(
        &mut self,
        node: Key<'id, ImportNamespaceSpecifier>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ImportNamespaceSpecifier>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_import_attribute(
        &mut self,
        node: Key<'id, ImportAttribute>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ImportAttribute>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_import_attribute(
        &mut self,
        node: Key<'id, ImportAttribute>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ImportAttribute>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_export_named_declaration(
        &mut self,
        node: Key<'id, ExportNamedDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ExportNamedDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_export_named_declaration(
        &mut self,
        node: Key<'id, ExportNamedDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ExportNamedDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_export_default_declaration(
        &mut self,
        node: Key<'id, ExportDefaultDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ExportDefaultDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_export_default_declaration(
        &mut self,
        node: Key<'id, ExportDefaultDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ExportDefaultDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_export_all_declaration(
        &mut self,
        node: Key<'id, ExportAllDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ExportAllDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_export_all_declaration(
        &mut self,
        node: Key<'id, ExportAllDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ExportAllDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_export_specifier(
        &mut self,
        node: Key<'id, ExportSpecifier>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ExportSpecifier>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_export_specifier(
        &mut self,
        node: Key<'id, ExportSpecifier>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, ExportSpecifier>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_hashbang(
        &mut self,
        node: Key<'id, Hashbang>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, Hashbang>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_hashbang(
        &mut self,
        node: Key<'id, Hashbang>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, Hashbang>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_type(
        &mut self,
        node: Key<'id, TsType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_type(
        &mut self,
        node: Key<'id, TsType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_type_name(
        &mut self,
        node: Key<'id, TsTypeName>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeName>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_type_name(
        &mut self,
        node: Key<'id, TsTypeName>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeName>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_qualified_name_left(
        &mut self,
        node: Key<'id, TsQualifiedNameLeft>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsQualifiedNameLeft>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_qualified_name_left(
        &mut self,
        node: Key<'id, TsQualifiedNameLeft>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsQualifiedNameLeft>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_import_type_qualifier(
        &mut self,
        node: Key<'id, TsImportTypeQualifier>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsImportTypeQualifier>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_import_type_qualifier(
        &mut self,
        node: Key<'id, TsImportTypeQualifier>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsImportTypeQualifier>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_type_query_expr_name(
        &mut self,
        node: Key<'id, TsTypeQueryExprName>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeQueryExprName>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_type_query_expr_name(
        &mut self,
        node: Key<'id, TsTypeQueryExprName>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeQueryExprName>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_literal(
        &mut self,
        node: Key<'id, TsLiteral>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsLiteral>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_literal(
        &mut self,
        node: Key<'id, TsLiteral>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsLiteral>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_tuple_element(
        &mut self,
        node: Key<'id, TsTupleElement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTupleElement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_tuple_element(
        &mut self,
        node: Key<'id, TsTupleElement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTupleElement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_type_element(
        &mut self,
        node: Key<'id, TsTypeElement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeElement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_type_element(
        &mut self,
        node: Key<'id, TsTypeElement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeElement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_type_predicate_name(
        &mut self,
        node: Key<'id, TsTypePredicateName>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypePredicateName>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_type_predicate_name(
        &mut self,
        node: Key<'id, TsTypePredicateName>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypePredicateName>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_enum_member_name(
        &mut self,
        node: Key<'id, TsEnumMemberName>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsEnumMemberName>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_enum_member_name(
        &mut self,
        node: Key<'id, TsEnumMemberName>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsEnumMemberName>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_module_name(
        &mut self,
        node: Key<'id, TsModuleName>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsModuleName>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_module_name(
        &mut self,
        node: Key<'id, TsModuleName>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsModuleName>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_module_body(
        &mut self,
        node: Key<'id, TsModuleBody>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsModuleBody>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_module_body(
        &mut self,
        node: Key<'id, TsModuleBody>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsModuleBody>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_module_reference(
        &mut self,
        node: Key<'id, TsModuleReference>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsModuleReference>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_module_reference(
        &mut self,
        node: Key<'id, TsModuleReference>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsModuleReference>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_function(
        &mut self,
        node: Key<'id, TsFunction>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsFunction>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_function(
        &mut self,
        node: Key<'id, TsFunction>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsFunction>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_method_definition(
        &mut self,
        node: Key<'id, TsMethodDefinition>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsMethodDefinition>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_method_definition(
        &mut self,
        node: Key<'id, TsMethodDefinition>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsMethodDefinition>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_type_annotation(
        &mut self,
        node: Key<'id, TsTypeAnnotation>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeAnnotation>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_type_annotation(
        &mut self,
        node: Key<'id, TsTypeAnnotation>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeAnnotation>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_any_keyword(
        &mut self,
        node: Key<'id, TsAnyKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsAnyKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_any_keyword(
        &mut self,
        node: Key<'id, TsAnyKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsAnyKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_unknown_keyword(
        &mut self,
        node: Key<'id, TsUnknownKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsUnknownKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_unknown_keyword(
        &mut self,
        node: Key<'id, TsUnknownKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsUnknownKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_never_keyword(
        &mut self,
        node: Key<'id, TsNeverKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsNeverKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_never_keyword(
        &mut self,
        node: Key<'id, TsNeverKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsNeverKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_void_keyword(
        &mut self,
        node: Key<'id, TsVoidKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsVoidKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_void_keyword(
        &mut self,
        node: Key<'id, TsVoidKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsVoidKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_null_keyword(
        &mut self,
        node: Key<'id, TsNullKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsNullKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_null_keyword(
        &mut self,
        node: Key<'id, TsNullKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsNullKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_undefined_keyword(
        &mut self,
        node: Key<'id, TsUndefinedKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsUndefinedKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_undefined_keyword(
        &mut self,
        node: Key<'id, TsUndefinedKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsUndefinedKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_string_keyword(
        &mut self,
        node: Key<'id, TsStringKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsStringKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_string_keyword(
        &mut self,
        node: Key<'id, TsStringKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsStringKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_number_keyword(
        &mut self,
        node: Key<'id, TsNumberKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsNumberKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_number_keyword(
        &mut self,
        node: Key<'id, TsNumberKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsNumberKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_big_int_keyword(
        &mut self,
        node: Key<'id, TsBigIntKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsBigIntKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_big_int_keyword(
        &mut self,
        node: Key<'id, TsBigIntKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsBigIntKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_boolean_keyword(
        &mut self,
        node: Key<'id, TsBooleanKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsBooleanKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_boolean_keyword(
        &mut self,
        node: Key<'id, TsBooleanKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsBooleanKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_symbol_keyword(
        &mut self,
        node: Key<'id, TsSymbolKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsSymbolKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_symbol_keyword(
        &mut self,
        node: Key<'id, TsSymbolKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsSymbolKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_object_keyword(
        &mut self,
        node: Key<'id, TsObjectKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsObjectKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_object_keyword(
        &mut self,
        node: Key<'id, TsObjectKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsObjectKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_intrinsic_keyword(
        &mut self,
        node: Key<'id, TsIntrinsicKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsIntrinsicKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_intrinsic_keyword(
        &mut self,
        node: Key<'id, TsIntrinsicKeyword>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsIntrinsicKeyword>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_this_type(
        &mut self,
        node: Key<'id, TsThisType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsThisType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_this_type(
        &mut self,
        node: Key<'id, TsThisType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsThisType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_type_reference(
        &mut self,
        node: Key<'id, TsTypeReference>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeReference>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_type_reference(
        &mut self,
        node: Key<'id, TsTypeReference>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeReference>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_qualified_name(
        &mut self,
        node: Key<'id, TsQualifiedName>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsQualifiedName>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_qualified_name(
        &mut self,
        node: Key<'id, TsQualifiedName>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsQualifiedName>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_type_query(
        &mut self,
        node: Key<'id, TsTypeQuery>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeQuery>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_type_query(
        &mut self,
        node: Key<'id, TsTypeQuery>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeQuery>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_import_type(
        &mut self,
        node: Key<'id, TsImportType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsImportType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_import_type(
        &mut self,
        node: Key<'id, TsImportType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsImportType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_type_parameter(
        &mut self,
        node: Key<'id, TsTypeParameter>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeParameter>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_type_parameter(
        &mut self,
        node: Key<'id, TsTypeParameter>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeParameter>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_type_parameter_declaration(
        &mut self,
        node: Key<'id, TsTypeParameterDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeParameterDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_type_parameter_declaration(
        &mut self,
        node: Key<'id, TsTypeParameterDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeParameterDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_type_parameter_instantiation(
        &mut self,
        node: Key<'id, TsTypeParameterInstantiation>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeParameterInstantiation>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_type_parameter_instantiation(
        &mut self,
        node: Key<'id, TsTypeParameterInstantiation>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeParameterInstantiation>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_literal_type(
        &mut self,
        node: Key<'id, TsLiteralType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsLiteralType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_literal_type(
        &mut self,
        node: Key<'id, TsLiteralType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsLiteralType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_template_literal_type(
        &mut self,
        node: Key<'id, TsTemplateLiteralType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTemplateLiteralType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_template_literal_type(
        &mut self,
        node: Key<'id, TsTemplateLiteralType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTemplateLiteralType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_array_type(
        &mut self,
        node: Key<'id, TsArrayType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsArrayType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_array_type(
        &mut self,
        node: Key<'id, TsArrayType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsArrayType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_indexed_access_type(
        &mut self,
        node: Key<'id, TsIndexedAccessType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsIndexedAccessType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_indexed_access_type(
        &mut self,
        node: Key<'id, TsIndexedAccessType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsIndexedAccessType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_tuple_type(
        &mut self,
        node: Key<'id, TsTupleType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTupleType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_tuple_type(
        &mut self,
        node: Key<'id, TsTupleType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTupleType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_named_tuple_member(
        &mut self,
        node: Key<'id, TsNamedTupleMember>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsNamedTupleMember>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_named_tuple_member(
        &mut self,
        node: Key<'id, TsNamedTupleMember>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsNamedTupleMember>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_optional_type(
        &mut self,
        node: Key<'id, TsOptionalType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsOptionalType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_optional_type(
        &mut self,
        node: Key<'id, TsOptionalType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsOptionalType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_rest_type(
        &mut self,
        node: Key<'id, TsRestType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsRestType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_rest_type(
        &mut self,
        node: Key<'id, TsRestType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsRestType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_js_doc_nullable_type(
        &mut self,
        node: Key<'id, TsJsDocNullableType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsJsDocNullableType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_js_doc_nullable_type(
        &mut self,
        node: Key<'id, TsJsDocNullableType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsJsDocNullableType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_js_doc_non_nullable_type(
        &mut self,
        node: Key<'id, TsJsDocNonNullableType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsJsDocNonNullableType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_js_doc_non_nullable_type(
        &mut self,
        node: Key<'id, TsJsDocNonNullableType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsJsDocNonNullableType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_js_doc_unknown_type(
        &mut self,
        node: Key<'id, TsJsDocUnknownType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsJsDocUnknownType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_js_doc_unknown_type(
        &mut self,
        node: Key<'id, TsJsDocUnknownType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsJsDocUnknownType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_union_type(
        &mut self,
        node: Key<'id, TsUnionType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsUnionType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_union_type(
        &mut self,
        node: Key<'id, TsUnionType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsUnionType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_intersection_type(
        &mut self,
        node: Key<'id, TsIntersectionType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsIntersectionType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_intersection_type(
        &mut self,
        node: Key<'id, TsIntersectionType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsIntersectionType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_conditional_type(
        &mut self,
        node: Key<'id, TsConditionalType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsConditionalType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_conditional_type(
        &mut self,
        node: Key<'id, TsConditionalType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsConditionalType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_infer_type(
        &mut self,
        node: Key<'id, TsInferType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsInferType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_infer_type(
        &mut self,
        node: Key<'id, TsInferType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsInferType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_type_operator(
        &mut self,
        node: Key<'id, TsTypeOperator>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeOperator>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_type_operator(
        &mut self,
        node: Key<'id, TsTypeOperator>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeOperator>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_parenthesized_type(
        &mut self,
        node: Key<'id, TsParenthesizedType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsParenthesizedType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_parenthesized_type(
        &mut self,
        node: Key<'id, TsParenthesizedType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsParenthesizedType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_function_type(
        &mut self,
        node: Key<'id, TsFunctionType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsFunctionType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_function_type(
        &mut self,
        node: Key<'id, TsFunctionType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsFunctionType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_constructor_type(
        &mut self,
        node: Key<'id, TsConstructorType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsConstructorType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_constructor_type(
        &mut self,
        node: Key<'id, TsConstructorType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsConstructorType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_type_predicate(
        &mut self,
        node: Key<'id, TsTypePredicate>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypePredicate>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_type_predicate(
        &mut self,
        node: Key<'id, TsTypePredicate>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypePredicate>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_type_literal(
        &mut self,
        node: Key<'id, TsTypeLiteral>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeLiteral>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_type_literal(
        &mut self,
        node: Key<'id, TsTypeLiteral>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeLiteral>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_mapped_type(
        &mut self,
        node: Key<'id, TsMappedType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsMappedType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_mapped_type(
        &mut self,
        node: Key<'id, TsMappedType>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsMappedType>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_property_signature(
        &mut self,
        node: Key<'id, TsPropertySignature>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsPropertySignature>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_property_signature(
        &mut self,
        node: Key<'id, TsPropertySignature>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsPropertySignature>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_method_signature(
        &mut self,
        node: Key<'id, TsMethodSignature>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsMethodSignature>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_method_signature(
        &mut self,
        node: Key<'id, TsMethodSignature>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsMethodSignature>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_call_signature_declaration(
        &mut self,
        node: Key<'id, TsCallSignatureDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsCallSignatureDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_call_signature_declaration(
        &mut self,
        node: Key<'id, TsCallSignatureDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsCallSignatureDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_construct_signature_declaration(
        &mut self,
        node: Key<'id, TsConstructSignatureDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsConstructSignatureDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_construct_signature_declaration(
        &mut self,
        node: Key<'id, TsConstructSignatureDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsConstructSignatureDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_index_signature(
        &mut self,
        node: Key<'id, TsIndexSignature>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsIndexSignature>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_index_signature(
        &mut self,
        node: Key<'id, TsIndexSignature>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsIndexSignature>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_type_alias_declaration(
        &mut self,
        node: Key<'id, TsTypeAliasDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeAliasDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_type_alias_declaration(
        &mut self,
        node: Key<'id, TsTypeAliasDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeAliasDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_interface_declaration(
        &mut self,
        node: Key<'id, TsInterfaceDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsInterfaceDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_interface_declaration(
        &mut self,
        node: Key<'id, TsInterfaceDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsInterfaceDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_interface_body(
        &mut self,
        node: Key<'id, TsInterfaceBody>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsInterfaceBody>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_interface_body(
        &mut self,
        node: Key<'id, TsInterfaceBody>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsInterfaceBody>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_interface_heritage(
        &mut self,
        node: Key<'id, TsInterfaceHeritage>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsInterfaceHeritage>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_interface_heritage(
        &mut self,
        node: Key<'id, TsInterfaceHeritage>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsInterfaceHeritage>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_class_implements(
        &mut self,
        node: Key<'id, TsClassImplements>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsClassImplements>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_class_implements(
        &mut self,
        node: Key<'id, TsClassImplements>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsClassImplements>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_enum_declaration(
        &mut self,
        node: Key<'id, TsEnumDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsEnumDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_enum_declaration(
        &mut self,
        node: Key<'id, TsEnumDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsEnumDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_enum_body(
        &mut self,
        node: Key<'id, TsEnumBody>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsEnumBody>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_enum_body(
        &mut self,
        node: Key<'id, TsEnumBody>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsEnumBody>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_enum_member(
        &mut self,
        node: Key<'id, TsEnumMember>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsEnumMember>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_enum_member(
        &mut self,
        node: Key<'id, TsEnumMember>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsEnumMember>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_module_declaration(
        &mut self,
        node: Key<'id, TsModuleDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsModuleDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_module_declaration(
        &mut self,
        node: Key<'id, TsModuleDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsModuleDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_module_block(
        &mut self,
        node: Key<'id, TsModuleBlock>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsModuleBlock>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_module_block(
        &mut self,
        node: Key<'id, TsModuleBlock>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsModuleBlock>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_global_declaration(
        &mut self,
        node: Key<'id, TsGlobalDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsGlobalDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_global_declaration(
        &mut self,
        node: Key<'id, TsGlobalDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsGlobalDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_parameter_property(
        &mut self,
        node: Key<'id, TsParameterProperty>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsParameterProperty>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_parameter_property(
        &mut self,
        node: Key<'id, TsParameterProperty>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsParameterProperty>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_this_parameter(
        &mut self,
        node: Key<'id, TsThisParameter>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsThisParameter>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_this_parameter(
        &mut self,
        node: Key<'id, TsThisParameter>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsThisParameter>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_as_expression(
        &mut self,
        node: Key<'id, TsAsExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsAsExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_as_expression(
        &mut self,
        node: Key<'id, TsAsExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsAsExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_satisfies_expression(
        &mut self,
        node: Key<'id, TsSatisfiesExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsSatisfiesExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_satisfies_expression(
        &mut self,
        node: Key<'id, TsSatisfiesExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsSatisfiesExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_type_assertion(
        &mut self,
        node: Key<'id, TsTypeAssertion>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeAssertion>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_type_assertion(
        &mut self,
        node: Key<'id, TsTypeAssertion>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsTypeAssertion>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_non_null_expression(
        &mut self,
        node: Key<'id, TsNonNullExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsNonNullExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_non_null_expression(
        &mut self,
        node: Key<'id, TsNonNullExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsNonNullExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_instantiation_expression(
        &mut self,
        node: Key<'id, TsInstantiationExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsInstantiationExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_instantiation_expression(
        &mut self,
        node: Key<'id, TsInstantiationExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsInstantiationExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_export_assignment(
        &mut self,
        node: Key<'id, TsExportAssignment>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsExportAssignment>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_export_assignment(
        &mut self,
        node: Key<'id, TsExportAssignment>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsExportAssignment>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_namespace_export_declaration(
        &mut self,
        node: Key<'id, TsNamespaceExportDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsNamespaceExportDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_namespace_export_declaration(
        &mut self,
        node: Key<'id, TsNamespaceExportDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsNamespaceExportDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_import_equals_declaration(
        &mut self,
        node: Key<'id, TsImportEqualsDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsImportEqualsDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_import_equals_declaration(
        &mut self,
        node: Key<'id, TsImportEqualsDeclaration>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsImportEqualsDeclaration>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_external_module_reference(
        &mut self,
        node: Key<'id, TsExternalModuleReference>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsExternalModuleReference>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_external_module_reference(
        &mut self,
        node: Key<'id, TsExternalModuleReference>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsExternalModuleReference>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_ts_index_signature_parameter(
        &mut self,
        node: Key<'id, TsIndexSignatureParameter>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsIndexSignatureParameter>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_ts_index_signature_parameter(
        &mut self,
        node: Key<'id, TsIndexSignatureParameter>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, TsIndexSignatureParameter>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_jsx_element_name(
        &mut self,
        node: Key<'id, JsxElementName>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxElementName>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_jsx_element_name(
        &mut self,
        node: Key<'id, JsxElementName>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxElementName>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_jsx_member_expression_object(
        &mut self,
        node: Key<'id, JsxMemberExpressionObject>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxMemberExpressionObject>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_jsx_member_expression_object(
        &mut self,
        node: Key<'id, JsxMemberExpressionObject>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxMemberExpressionObject>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_jsx_attribute_name(
        &mut self,
        node: Key<'id, JsxAttributeName>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxAttributeName>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_jsx_attribute_name(
        &mut self,
        node: Key<'id, JsxAttributeName>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxAttributeName>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_jsx_attribute_item(
        &mut self,
        node: Key<'id, JsxAttributeItem>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxAttributeItem>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_jsx_attribute_item(
        &mut self,
        node: Key<'id, JsxAttributeItem>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxAttributeItem>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_jsx_attribute_value(
        &mut self,
        node: Key<'id, JsxAttributeValue>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxAttributeValue>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_jsx_attribute_value(
        &mut self,
        node: Key<'id, JsxAttributeValue>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxAttributeValue>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_jsx_expression(
        &mut self,
        node: Key<'id, JsxExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_jsx_expression(
        &mut self,
        node: Key<'id, JsxExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_jsx_child(
        &mut self,
        node: Key<'id, JsxChild>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxChild>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_jsx_child(
        &mut self,
        node: Key<'id, JsxChild>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxChild>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_jsx_element(
        &mut self,
        node: Key<'id, JsxElement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxElement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_jsx_element(
        &mut self,
        node: Key<'id, JsxElement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxElement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_jsx_opening_element(
        &mut self,
        node: Key<'id, JsxOpeningElement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxOpeningElement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_jsx_opening_element(
        &mut self,
        node: Key<'id, JsxOpeningElement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxOpeningElement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_jsx_closing_element(
        &mut self,
        node: Key<'id, JsxClosingElement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxClosingElement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_jsx_closing_element(
        &mut self,
        node: Key<'id, JsxClosingElement>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxClosingElement>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_jsx_fragment(
        &mut self,
        node: Key<'id, JsxFragment>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxFragment>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_jsx_fragment(
        &mut self,
        node: Key<'id, JsxFragment>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxFragment>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_jsx_opening_fragment(
        &mut self,
        node: Key<'id, JsxOpeningFragment>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxOpeningFragment>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_jsx_opening_fragment(
        &mut self,
        node: Key<'id, JsxOpeningFragment>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxOpeningFragment>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_jsx_closing_fragment(
        &mut self,
        node: Key<'id, JsxClosingFragment>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxClosingFragment>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_jsx_closing_fragment(
        &mut self,
        node: Key<'id, JsxClosingFragment>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxClosingFragment>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_jsx_identifier(
        &mut self,
        node: Key<'id, JsxIdentifier>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxIdentifier>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_jsx_identifier(
        &mut self,
        node: Key<'id, JsxIdentifier>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxIdentifier>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_jsx_namespaced_name(
        &mut self,
        node: Key<'id, JsxNamespacedName>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxNamespacedName>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_jsx_namespaced_name(
        &mut self,
        node: Key<'id, JsxNamespacedName>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxNamespacedName>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_jsx_member_expression(
        &mut self,
        node: Key<'id, JsxMemberExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxMemberExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_jsx_member_expression(
        &mut self,
        node: Key<'id, JsxMemberExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxMemberExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_jsx_attribute(
        &mut self,
        node: Key<'id, JsxAttribute>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxAttribute>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_jsx_attribute(
        &mut self,
        node: Key<'id, JsxAttribute>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxAttribute>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_jsx_spread_attribute(
        &mut self,
        node: Key<'id, JsxSpreadAttribute>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxSpreadAttribute>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_jsx_spread_attribute(
        &mut self,
        node: Key<'id, JsxSpreadAttribute>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxSpreadAttribute>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_jsx_expression_container(
        &mut self,
        node: Key<'id, JsxExpressionContainer>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxExpressionContainer>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_jsx_expression_container(
        &mut self,
        node: Key<'id, JsxExpressionContainer>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxExpressionContainer>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_jsx_empty_expression(
        &mut self,
        node: Key<'id, JsxEmptyExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxEmptyExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_jsx_empty_expression(
        &mut self,
        node: Key<'id, JsxEmptyExpression>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxEmptyExpression>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_jsx_text(
        &mut self,
        node: Key<'id, JsxText>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxText>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_jsx_text(
        &mut self,
        node: Key<'id, JsxText>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxText>> {
        TraverseAction::Continue
    }
    #[inline]
    fn enter_jsx_spread_child(
        &mut self,
        node: Key<'id, JsxSpreadChild>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxSpreadChild>> {
        TraverseAction::Continue
    }
    #[inline]
    fn exit_jsx_spread_child(
        &mut self,
        node: Key<'id, JsxSpreadChild>,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Key<'id, JsxSpreadChild>> {
        TraverseAction::Continue
    }
}
/// Walks a branded node mutably and returns the disposition to its owning slot.
pub trait TraverseMutWith<'a, 'id, State = ()>: Sized {
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self>;
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, Program> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_program(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(Program(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, Stmt> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_stmt(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(Stmt(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, Decl> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_decl(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(Decl(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, Expr> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_expr(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(Expr(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, BindingPattern> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_binding_pattern(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(BindingPattern(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, AssignmentTarget> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_assignment_target(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(AssignmentTarget(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, SimpleAssignmentTarget> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_simple_assignment_target(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(SimpleAssignmentTarget(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, PropertyKey> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_property_key(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(PropertyKey(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ModuleExportName> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_module_export_name(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ModuleExportName(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, Argument> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_argument(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(Argument(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ObjectPropertyKind> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_object_property_kind(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ObjectPropertyKind(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ForStatementInit> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_for_statement_init(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ForStatementInit(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ForStatementLeft> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_for_statement_left(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ForStatementLeft(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ArrowFunctionBody> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_arrow_function_body(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ArrowFunctionBody(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, FormalParameterItem> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_formal_parameter_item(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(FormalParameterItem(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, FormalParameterPattern> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_formal_parameter_pattern(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(FormalParameterPattern(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ClassElement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_class_element(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ClassElement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ImportDeclarationSpecifier> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_import_declaration_specifier(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ImportDeclarationSpecifier(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ExportDefaultDeclarationKind> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_export_default_declaration_kind(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ExportDefaultDeclarationKind(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, Super> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_super(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(Super(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ThisExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_this_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ThisExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, StringLiteral> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_string_literal(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(StringLiteral(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, NumericLiteral> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_numeric_literal(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(NumericLiteral(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, BigIntLiteral> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_big_int_literal(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(BigIntLiteral(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, BooleanLiteral> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_boolean_literal(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(BooleanLiteral(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, NullLiteral> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_null_literal(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(NullLiteral(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, RegExpLiteral> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_reg_exp_literal(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(RegExpLiteral(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TemplateLiteral> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_template_literal(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TemplateLiteral(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TemplateElement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_template_element(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TemplateElement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, IdentifierReference> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_identifier_reference(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(IdentifierReference(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, PrivateIdentifier> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_private_identifier(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(PrivateIdentifier(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, BindingIdentifier> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_binding_identifier(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(BindingIdentifier(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, IdentifierName> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_identifier_name(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(IdentifierName(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, LabelIdentifier> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_label_identifier(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(LabelIdentifier(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, AssignmentPattern> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_assignment_pattern(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(AssignmentPattern(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, BindingRestElement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_binding_rest_element(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(BindingRestElement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ArrayPattern> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_array_pattern(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ArrayPattern(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ObjectPattern> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_object_pattern(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ObjectPattern(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, BindingProperty> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_binding_property(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(BindingProperty(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, BinaryExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_binary_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(BinaryExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, LogicalExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_logical_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(LogicalExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ConditionalExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_conditional_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ConditionalExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, UnaryExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_unary_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(UnaryExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, UpdateExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_update_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(UpdateExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, AssignmentExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_assignment_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(AssignmentExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, VariableDeclaration> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_variable_declaration(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(VariableDeclaration(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, VariableDeclarator> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_variable_declarator(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(VariableDeclarator(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, IfStatement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_if_statement(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(IfStatement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, SwitchStatement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_switch_statement(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(SwitchStatement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, SwitchCase> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_switch_case(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(SwitchCase(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ForStatement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_for_statement(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ForStatement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ForInStatement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_for_in_statement(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ForInStatement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ForOfStatement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_for_of_statement(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ForOfStatement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TryStatement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_try_statement(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TryStatement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, CatchClause> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_catch_clause(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(CatchClause(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, BreakStatement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_break_statement(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(BreakStatement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ContinueStatement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_continue_statement(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ContinueStatement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, LabeledStatement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_labeled_statement(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(LabeledStatement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ExpressionStatement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_expression_statement(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ExpressionStatement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ReturnStatement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_return_statement(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ReturnStatement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ThrowStatement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_throw_statement(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ThrowStatement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, DebuggerStatement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_debugger_statement(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(DebuggerStatement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, EmptyStatement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_empty_statement(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(EmptyStatement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, Directive> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_directive(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(Directive(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, Decorator> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_decorator(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(Decorator(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, Class> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_class(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(Class(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ClassBody> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_class_body(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ClassBody(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, MethodDefinition> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_method_definition(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(MethodDefinition(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, PropertyDefinition> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_property_definition(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(PropertyDefinition(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, StaticBlock> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_static_block(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(StaticBlock(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, Function> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_function(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(Function(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, FunctionBody> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_function_body(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(FunctionBody(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, BlockStatement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_block_statement(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(BlockStatement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, WhileStatement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_while_statement(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(WhileStatement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, DoWhileStatement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_do_while_statement(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(DoWhileStatement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, WithStatement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_with_statement(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(WithStatement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, FormalParameters> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_formal_parameters(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(FormalParameters(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, FormalParameter> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_formal_parameter(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(FormalParameter(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, FormalParameterRest> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_formal_parameter_rest(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(FormalParameterRest(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ArrayExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_array_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ArrayExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ObjectExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_object_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ObjectExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, SpreadElement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_spread_element(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(SpreadElement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ObjectProperty> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_object_property(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ObjectProperty(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ParenthesizedExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_parenthesized_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ParenthesizedExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ArrowFunctionExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_arrow_function_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ArrowFunctionExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, SequenceExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_sequence_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(SequenceExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, MemberExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_member_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(MemberExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, CallExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_call_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(CallExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ChainExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_chain_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ChainExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TaggedTemplateExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_tagged_template_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TaggedTemplateExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, NewExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_new_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(NewExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, AwaitExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_await_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(AwaitExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, YieldExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_yield_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(YieldExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, MetaProperty> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_meta_property(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(MetaProperty(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ImportExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_import_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ImportExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ImportDeclaration> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_import_declaration(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ImportDeclaration(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ImportSpecifier> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_import_specifier(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ImportSpecifier(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ImportDefaultSpecifier> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_import_default_specifier(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ImportDefaultSpecifier(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ImportNamespaceSpecifier> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_import_namespace_specifier(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ImportNamespaceSpecifier(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ImportAttribute> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_import_attribute(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ImportAttribute(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ExportNamedDeclaration> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_export_named_declaration(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ExportNamedDeclaration(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ExportDefaultDeclaration> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_export_default_declaration(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ExportDefaultDeclaration(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ExportAllDeclaration> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_export_all_declaration(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ExportAllDeclaration(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, ExportSpecifier> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_export_specifier(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(ExportSpecifier(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, Hashbang> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_hashbang(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(Hashbang(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsType> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        if !T::VISIT_TS_TYPES {
            return TraverseAction::Continue;
        }
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_type(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsType(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsTypeName> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_type_name(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsTypeName(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsQualifiedNameLeft> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_qualified_name_left(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsQualifiedNameLeft(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsImportTypeQualifier> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_import_type_qualifier(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsImportTypeQualifier(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsTypeQueryExprName> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_type_query_expr_name(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsTypeQueryExprName(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsLiteral> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_literal(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsLiteral(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsTupleElement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_tuple_element(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsTupleElement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsTypeElement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_type_element(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsTypeElement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsTypePredicateName> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_type_predicate_name(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsTypePredicateName(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsEnumMemberName> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_enum_member_name(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsEnumMemberName(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsModuleName> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_module_name(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsModuleName(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsModuleBody> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_module_body(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsModuleBody(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsModuleReference> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_module_reference(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsModuleReference(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsFunction> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_function(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsFunction(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsMethodDefinition> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_method_definition(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsMethodDefinition(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsTypeAnnotation> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        if !T::VISIT_TS_TYPES {
            return TraverseAction::Continue;
        }
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_type_annotation(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsTypeAnnotation(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsAnyKeyword> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_any_keyword(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsAnyKeyword(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsUnknownKeyword> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_unknown_keyword(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsUnknownKeyword(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsNeverKeyword> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_never_keyword(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsNeverKeyword(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsVoidKeyword> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_void_keyword(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsVoidKeyword(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsNullKeyword> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_null_keyword(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsNullKeyword(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsUndefinedKeyword> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_undefined_keyword(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsUndefinedKeyword(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsStringKeyword> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_string_keyword(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsStringKeyword(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsNumberKeyword> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_number_keyword(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsNumberKeyword(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsBigIntKeyword> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_big_int_keyword(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsBigIntKeyword(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsBooleanKeyword> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_boolean_keyword(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsBooleanKeyword(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsSymbolKeyword> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_symbol_keyword(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsSymbolKeyword(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsObjectKeyword> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_object_keyword(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsObjectKeyword(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsIntrinsicKeyword> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_intrinsic_keyword(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsIntrinsicKeyword(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsThisType> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_this_type(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsThisType(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsTypeReference> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_type_reference(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsTypeReference(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsQualifiedName> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_qualified_name(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsQualifiedName(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsTypeQuery> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_type_query(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsTypeQuery(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsImportType> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_import_type(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsImportType(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsTypeParameter> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_type_parameter(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsTypeParameter(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsTypeParameterDeclaration> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        if !T::VISIT_TS_TYPES {
            return TraverseAction::Continue;
        }
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_type_parameter_declaration(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsTypeParameterDeclaration(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsTypeParameterInstantiation> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        if !T::VISIT_TS_TYPES {
            return TraverseAction::Continue;
        }
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_type_parameter_instantiation(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsTypeParameterInstantiation(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsLiteralType> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_literal_type(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsLiteralType(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsTemplateLiteralType> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_template_literal_type(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsTemplateLiteralType(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsArrayType> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_array_type(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsArrayType(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsIndexedAccessType> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_indexed_access_type(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsIndexedAccessType(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsTupleType> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_tuple_type(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsTupleType(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsNamedTupleMember> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_named_tuple_member(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsNamedTupleMember(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsOptionalType> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_optional_type(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsOptionalType(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsRestType> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_rest_type(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsRestType(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsJsDocNullableType> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_js_doc_nullable_type(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsJsDocNullableType(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsJsDocNonNullableType> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_js_doc_non_nullable_type(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsJsDocNonNullableType(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsJsDocUnknownType> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_js_doc_unknown_type(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsJsDocUnknownType(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsUnionType> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_union_type(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsUnionType(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsIntersectionType> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_intersection_type(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsIntersectionType(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsConditionalType> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_conditional_type(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsConditionalType(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsInferType> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_infer_type(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsInferType(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsTypeOperator> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_type_operator(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsTypeOperator(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsParenthesizedType> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_parenthesized_type(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsParenthesizedType(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsFunctionType> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_function_type(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsFunctionType(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsConstructorType> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_constructor_type(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsConstructorType(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsTypePredicate> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_type_predicate(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsTypePredicate(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsTypeLiteral> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_type_literal(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsTypeLiteral(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsMappedType> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_mapped_type(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsMappedType(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsPropertySignature> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_property_signature(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsPropertySignature(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsMethodSignature> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_method_signature(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsMethodSignature(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsCallSignatureDeclaration> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_call_signature_declaration(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsCallSignatureDeclaration(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsConstructSignatureDeclaration> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_construct_signature_declaration(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsConstructSignatureDeclaration(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsIndexSignature> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        if !T::VISIT_TS_TYPES {
            return TraverseAction::Continue;
        }
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_index_signature(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsIndexSignature(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsTypeAliasDeclaration> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        if !T::VISIT_TS_TYPES {
            return TraverseAction::Continue;
        }
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_type_alias_declaration(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsTypeAliasDeclaration(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsInterfaceDeclaration> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        if !T::VISIT_TS_TYPES {
            return TraverseAction::Continue;
        }
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_interface_declaration(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsInterfaceDeclaration(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsInterfaceBody> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_interface_body(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsInterfaceBody(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsInterfaceHeritage> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_interface_heritage(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsInterfaceHeritage(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsClassImplements> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        if !T::VISIT_TS_TYPES {
            return TraverseAction::Continue;
        }
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_class_implements(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsClassImplements(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsEnumDeclaration> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_enum_declaration(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsEnumDeclaration(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsEnumBody> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_enum_body(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsEnumBody(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsEnumMember> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_enum_member(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsEnumMember(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsModuleDeclaration> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_module_declaration(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsModuleDeclaration(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsModuleBlock> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_module_block(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsModuleBlock(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsGlobalDeclaration> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        if !T::VISIT_TS_TYPES {
            return TraverseAction::Continue;
        }
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_global_declaration(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsGlobalDeclaration(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsParameterProperty> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_parameter_property(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsParameterProperty(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsThisParameter> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        if !T::VISIT_TS_TYPES {
            return TraverseAction::Continue;
        }
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_this_parameter(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsThisParameter(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsAsExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_as_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsAsExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsSatisfiesExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_satisfies_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsSatisfiesExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsTypeAssertion> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_type_assertion(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsTypeAssertion(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsNonNullExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_non_null_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsNonNullExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsInstantiationExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_instantiation_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsInstantiationExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsExportAssignment> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_export_assignment(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsExportAssignment(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsNamespaceExportDeclaration> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        if !T::VISIT_TS_TYPES {
            return TraverseAction::Continue;
        }
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_namespace_export_declaration(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsNamespaceExportDeclaration(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsImportEqualsDeclaration> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_import_equals_declaration(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsImportEqualsDeclaration(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsExternalModuleReference> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_external_module_reference(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsExternalModuleReference(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, TsIndexSignatureParameter> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_ts_index_signature_parameter(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(TsIndexSignatureParameter(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, JsxElementName> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_jsx_element_name(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(JsxElementName(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, JsxMemberExpressionObject> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_jsx_member_expression_object(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(JsxMemberExpressionObject(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, JsxAttributeName> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_jsx_attribute_name(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(JsxAttributeName(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, JsxAttributeItem> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_jsx_attribute_item(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(JsxAttributeItem(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, JsxAttributeValue> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_jsx_attribute_value(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(JsxAttributeValue(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, JsxExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_jsx_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(JsxExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, JsxChild> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_jsx_child(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(JsxChild(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, JsxElement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_jsx_element(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(JsxElement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, JsxOpeningElement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_jsx_opening_element(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(JsxOpeningElement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, JsxClosingElement> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_jsx_closing_element(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(JsxClosingElement(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, JsxFragment> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_jsx_fragment(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(JsxFragment(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, JsxOpeningFragment> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_jsx_opening_fragment(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(JsxOpeningFragment(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, JsxClosingFragment> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_jsx_closing_fragment(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(JsxClosingFragment(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, JsxIdentifier> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_jsx_identifier(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(JsxIdentifier(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, JsxNamespacedName> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_jsx_namespaced_name(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(JsxNamespacedName(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, JsxMemberExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_jsx_member_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(JsxMemberExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, JsxAttribute> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_jsx_attribute(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(JsxAttribute(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, JsxSpreadAttribute> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_jsx_spread_attribute(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(JsxSpreadAttribute(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, JsxExpressionContainer> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_jsx_expression_container(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(JsxExpressionContainer(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, JsxEmptyExpression> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_jsx_empty_expression(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(JsxEmptyExpression(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, JsxText> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_jsx_text(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(JsxText(id)))
            }
        }
    }
}
impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for Key<'id, JsxSpreadChild> {
    #[inline]
    fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
        self,
        traverser: &mut T,
        ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
    ) -> TraverseAction<Self> {
        let original = self.node_id();
        traverser.enter_node(original, ctx);
        let result = walk_mut_jsx_spread_child(self, traverser, ctx);
        traverser.exit_node(original, ctx);
        match result {
            WalkMut::Continue => TraverseAction::Continue,
            result => {
                std::hint::cold_path();
                result.into_action(|id| Key::new(JsxSpreadChild(id)))
            }
        }
    }
}
#[inline]
fn walk_mut_program<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, Program>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_program(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.directives(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_directives(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.body(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_body(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.hashbang(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_hashbang(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_program(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_stmt<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, Stmt>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_stmt(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::BlockStatement => {
            walk_mut_block_statement(Key::new(BlockStatement(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::BreakStatement => {
            walk_mut_break_statement(Key::new(BreakStatement(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::ContinueStatement => walk_mut_continue_statement(
            Key::new(ContinueStatement(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::DebuggerStatement => walk_mut_debugger_statement(
            Key::new(DebuggerStatement(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::DoWhileStatement => walk_mut_do_while_statement(
            Key::new(DoWhileStatement(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::EmptyStatement => {
            walk_mut_empty_statement(Key::new(EmptyStatement(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::ExpressionStatement => walk_mut_expression_statement(
            Key::new(ExpressionStatement(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::ForInStatement => {
            walk_mut_for_in_statement(Key::new(ForInStatement(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::ForOfStatement => {
            walk_mut_for_of_statement(Key::new(ForOfStatement(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::ForStatement => {
            walk_mut_for_statement(Key::new(ForStatement(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::IfStatement => {
            walk_mut_if_statement(Key::new(IfStatement(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::LabeledStatement => walk_mut_labeled_statement(
            Key::new(LabeledStatement(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::ReturnStatement => walk_mut_return_statement(
            Key::new(ReturnStatement(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::SwitchStatement => walk_mut_switch_statement(
            Key::new(SwitchStatement(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::ThrowStatement => {
            walk_mut_throw_statement(Key::new(ThrowStatement(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TryStatement => {
            walk_mut_try_statement(Key::new(TryStatement(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::WhileStatement => {
            walk_mut_while_statement(Key::new(WhileStatement(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::WithStatement => {
            walk_mut_with_statement(Key::new(WithStatement(node.raw.node_id())), traverser, ctx)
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
            walk_mut_decl(Key::new(Decl(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::ImportDeclaration => walk_mut_import_declaration(
            Key::new(ImportDeclaration(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::ExportNamedDeclaration => walk_mut_export_named_declaration(
            Key::new(ExportNamedDeclaration(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::ExportDefaultDeclaration => walk_mut_export_default_declaration(
            Key::new(ExportDefaultDeclaration(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::ExportAllDeclaration => walk_mut_export_all_declaration(
            Key::new(ExportAllDeclaration(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsExportAssignment => walk_mut_ts_export_assignment(
            Key::new(TsExportAssignment(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsNamespaceExportDeclaration => walk_mut_ts_namespace_export_declaration(
            Key::new(TsNamespaceExportDeclaration(node.raw.node_id())),
            traverser,
            ctx,
        ),
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_stmt(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_decl<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, Decl>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_decl(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::VariableDeclaration => walk_mut_variable_declaration(
            Key::new(VariableDeclaration(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::Function => {
            walk_mut_function(Key::new(Function(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::Class => walk_mut_class(Key::new(Class(node.raw.node_id())), traverser, ctx),
        NodeKind::TsFunction => {
            walk_mut_ts_function(Key::new(TsFunction(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsTypeAliasDeclaration => walk_mut_ts_type_alias_declaration(
            Key::new(TsTypeAliasDeclaration(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsInterfaceDeclaration => walk_mut_ts_interface_declaration(
            Key::new(TsInterfaceDeclaration(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsEnumDeclaration => walk_mut_ts_enum_declaration(
            Key::new(TsEnumDeclaration(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsModuleDeclaration => walk_mut_ts_module_declaration(
            Key::new(TsModuleDeclaration(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsGlobalDeclaration => walk_mut_ts_global_declaration(
            Key::new(TsGlobalDeclaration(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsImportEqualsDeclaration => walk_mut_ts_import_equals_declaration(
            Key::new(TsImportEqualsDeclaration(node.raw.node_id())),
            traverser,
            ctx,
        ),
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_decl(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_expr<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, Expr>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_expr(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::IdentifierReference => walk_mut_identifier_reference(
            Key::new(IdentifierReference(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::ThisExpression => {
            walk_mut_this_expression(Key::new(ThisExpression(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::Super => walk_mut_super(Key::new(Super(node.raw.node_id())), traverser, ctx),
        NodeKind::MetaProperty => {
            walk_mut_meta_property(Key::new(MetaProperty(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::StringLiteral => {
            walk_mut_string_literal(Key::new(StringLiteral(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::NumericLiteral => {
            walk_mut_numeric_literal(Key::new(NumericLiteral(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::BigIntLiteral => {
            walk_mut_big_int_literal(Key::new(BigIntLiteral(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::BooleanLiteral => {
            walk_mut_boolean_literal(Key::new(BooleanLiteral(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::NullLiteral => {
            walk_mut_null_literal(Key::new(NullLiteral(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::RegExpLiteral => {
            walk_mut_reg_exp_literal(Key::new(RegExpLiteral(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TemplateLiteral => walk_mut_template_literal(
            Key::new(TemplateLiteral(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::BinaryExpression => walk_mut_binary_expression(
            Key::new(BinaryExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::LogicalExpression => walk_mut_logical_expression(
            Key::new(LogicalExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::UnaryExpression => walk_mut_unary_expression(
            Key::new(UnaryExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::UpdateExpression => walk_mut_update_expression(
            Key::new(UpdateExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::AssignmentExpression => walk_mut_assignment_expression(
            Key::new(AssignmentExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::ConditionalExpression => walk_mut_conditional_expression(
            Key::new(ConditionalExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::SequenceExpression => walk_mut_sequence_expression(
            Key::new(SequenceExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::MemberExpression => walk_mut_member_expression(
            Key::new(MemberExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::CallExpression => {
            walk_mut_call_expression(Key::new(CallExpression(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::ChainExpression => walk_mut_chain_expression(
            Key::new(ChainExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::NewExpression => {
            walk_mut_new_expression(Key::new(NewExpression(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TaggedTemplateExpression => walk_mut_tagged_template_expression(
            Key::new(TaggedTemplateExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::ArrowFunctionExpression => walk_mut_arrow_function_expression(
            Key::new(ArrowFunctionExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::ArrayExpression => walk_mut_array_expression(
            Key::new(ArrayExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::ObjectExpression => walk_mut_object_expression(
            Key::new(ObjectExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::ParenthesizedExpression => walk_mut_parenthesized_expression(
            Key::new(ParenthesizedExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::Function => {
            walk_mut_function(Key::new(Function(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::Class => walk_mut_class(Key::new(Class(node.raw.node_id())), traverser, ctx),
        NodeKind::ImportExpression => walk_mut_import_expression(
            Key::new(ImportExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::AwaitExpression => walk_mut_await_expression(
            Key::new(AwaitExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::YieldExpression => walk_mut_yield_expression(
            Key::new(YieldExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::PrivateIdentifier => walk_mut_private_identifier(
            Key::new(PrivateIdentifier(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsAsExpression => {
            walk_mut_ts_as_expression(Key::new(TsAsExpression(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsSatisfiesExpression => walk_mut_ts_satisfies_expression(
            Key::new(TsSatisfiesExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsTypeAssertion => walk_mut_ts_type_assertion(
            Key::new(TsTypeAssertion(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsNonNullExpression => walk_mut_ts_non_null_expression(
            Key::new(TsNonNullExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsInstantiationExpression => walk_mut_ts_instantiation_expression(
            Key::new(TsInstantiationExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::JsxElement => {
            walk_mut_jsx_element(Key::new(JsxElement(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::JsxFragment => {
            walk_mut_jsx_fragment(Key::new(JsxFragment(node.raw.node_id())), traverser, ctx)
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_expr(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_binding_pattern<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, BindingPattern>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_binding_pattern(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::BindingIdentifier => walk_mut_binding_identifier(
            Key::new(BindingIdentifier(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::IdentifierReference
        | NodeKind::MemberExpression
        | NodeKind::TsAsExpression
        | NodeKind::TsSatisfiesExpression
        | NodeKind::TsTypeAssertion
        | NodeKind::TsNonNullExpression => walk_mut_simple_assignment_target(
            Key::new(SimpleAssignmentTarget(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::AssignmentPattern => walk_mut_assignment_pattern(
            Key::new(AssignmentPattern(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::BindingRestElement => walk_mut_binding_rest_element(
            Key::new(BindingRestElement(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::ArrayPattern => {
            walk_mut_array_pattern(Key::new(ArrayPattern(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::ObjectPattern => {
            walk_mut_object_pattern(Key::new(ObjectPattern(node.raw.node_id())), traverser, ctx)
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_binding_pattern(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_assignment_target<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, AssignmentTarget>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_assignment_target(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::IdentifierReference
        | NodeKind::MemberExpression
        | NodeKind::TsAsExpression
        | NodeKind::TsSatisfiesExpression
        | NodeKind::TsTypeAssertion
        | NodeKind::TsNonNullExpression => walk_mut_simple_assignment_target(
            Key::new(SimpleAssignmentTarget(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::ArrayPattern => {
            walk_mut_array_pattern(Key::new(ArrayPattern(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::ObjectPattern => {
            walk_mut_object_pattern(Key::new(ObjectPattern(node.raw.node_id())), traverser, ctx)
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_assignment_target(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_simple_assignment_target<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, SimpleAssignmentTarget>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_simple_assignment_target(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::IdentifierReference => walk_mut_identifier_reference(
            Key::new(IdentifierReference(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::MemberExpression => walk_mut_member_expression(
            Key::new(MemberExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsAsExpression => {
            walk_mut_ts_as_expression(Key::new(TsAsExpression(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsSatisfiesExpression => walk_mut_ts_satisfies_expression(
            Key::new(TsSatisfiesExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsTypeAssertion => walk_mut_ts_type_assertion(
            Key::new(TsTypeAssertion(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsNonNullExpression => walk_mut_ts_non_null_expression(
            Key::new(TsNonNullExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_simple_assignment_target(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_property_key<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, PropertyKey>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_property_key(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::IdentifierName => {
            walk_mut_identifier_name(Key::new(IdentifierName(node.raw.node_id())), traverser, ctx)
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
            walk_mut_expr(Key::new(Expr(node.raw.node_id())), traverser, ctx)
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_property_key(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_module_export_name<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ModuleExportName>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_module_export_name(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::IdentifierName => {
            walk_mut_identifier_name(Key::new(IdentifierName(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::StringLiteral => {
            walk_mut_string_literal(Key::new(StringLiteral(node.raw.node_id())), traverser, ctx)
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_module_export_name(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_argument<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, Argument>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_argument(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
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
            walk_mut_expr(Key::new(Expr(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::SpreadElement => {
            walk_mut_spread_element(Key::new(SpreadElement(node.raw.node_id())), traverser, ctx)
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_argument(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_object_property_kind<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ObjectPropertyKind>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_object_property_kind(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::ObjectProperty => {
            walk_mut_object_property(Key::new(ObjectProperty(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::SpreadElement => {
            walk_mut_spread_element(Key::new(SpreadElement(node.raw.node_id())), traverser, ctx)
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_object_property_kind(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_for_statement_init<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ForStatementInit>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_for_statement_init(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::VariableDeclaration => walk_mut_variable_declaration(
            Key::new(VariableDeclaration(node.raw.node_id())),
            traverser,
            ctx,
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
            walk_mut_expr(Key::new(Expr(node.raw.node_id())), traverser, ctx)
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_for_statement_init(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_for_statement_left<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ForStatementLeft>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_for_statement_left(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::VariableDeclaration => walk_mut_variable_declaration(
            Key::new(VariableDeclaration(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::IdentifierReference
        | NodeKind::MemberExpression
        | NodeKind::TsAsExpression
        | NodeKind::TsSatisfiesExpression
        | NodeKind::TsTypeAssertion
        | NodeKind::TsNonNullExpression
        | NodeKind::ArrayPattern
        | NodeKind::ObjectPattern => walk_mut_assignment_target(
            Key::new(AssignmentTarget(node.raw.node_id())),
            traverser,
            ctx,
        ),
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_for_statement_left(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_arrow_function_body<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ArrowFunctionBody>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_arrow_function_body(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::FunctionBody => {
            walk_mut_function_body(Key::new(FunctionBody(node.raw.node_id())), traverser, ctx)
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
            walk_mut_expr(Key::new(Expr(node.raw.node_id())), traverser, ctx)
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_arrow_function_body(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_formal_parameter_item<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, FormalParameterItem>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_formal_parameter_item(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::FormalParameter => walk_mut_formal_parameter(
            Key::new(FormalParameter(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsParameterProperty => walk_mut_ts_parameter_property(
            Key::new(TsParameterProperty(node.raw.node_id())),
            traverser,
            ctx,
        ),
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_formal_parameter_item(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_formal_parameter_pattern<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, FormalParameterPattern>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_formal_parameter_pattern(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::BindingIdentifier => walk_mut_binding_identifier(
            Key::new(BindingIdentifier(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::ArrayPattern => {
            walk_mut_array_pattern(Key::new(ArrayPattern(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::ObjectPattern => {
            walk_mut_object_pattern(Key::new(ObjectPattern(node.raw.node_id())), traverser, ctx)
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_formal_parameter_pattern(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_class_element<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ClassElement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_class_element(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::MethodDefinition => walk_mut_method_definition(
            Key::new(MethodDefinition(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::PropertyDefinition => walk_mut_property_definition(
            Key::new(PropertyDefinition(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::StaticBlock => {
            walk_mut_static_block(Key::new(StaticBlock(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsMethodDefinition => walk_mut_ts_method_definition(
            Key::new(TsMethodDefinition(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsIndexSignature => walk_mut_ts_index_signature(
            Key::new(TsIndexSignature(node.raw.node_id())),
            traverser,
            ctx,
        ),
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_class_element(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_import_declaration_specifier<
    'a,
    'id,
    State,
    T: ?Sized + TraverseMut<'a, 'id, State>,
>(
    node: Key<'id, ImportDeclarationSpecifier>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_import_declaration_specifier(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::ImportSpecifier => walk_mut_import_specifier(
            Key::new(ImportSpecifier(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::ImportDefaultSpecifier => walk_mut_import_default_specifier(
            Key::new(ImportDefaultSpecifier(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::ImportNamespaceSpecifier => walk_mut_import_namespace_specifier(
            Key::new(ImportNamespaceSpecifier(node.raw.node_id())),
            traverser,
            ctx,
        ),
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_import_declaration_specifier(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_export_default_declaration_kind<
    'a,
    'id,
    State,
    T: ?Sized + TraverseMut<'a, 'id, State>,
>(
    node: Key<'id, ExportDefaultDeclarationKind>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_export_default_declaration_kind(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::Function => {
            let concrete = Key::new(Function(node.raw.node_id()));
            if concrete.function_type(ctx.ast) == FunctionType::FunctionDeclaration {
                walk_mut_function(concrete, traverser, ctx)
            } else {
                walk_mut_expr(Key::new(Expr(node.raw.node_id())), traverser, ctx)
            }
        }
        NodeKind::Class => {
            let concrete = Key::new(Class(node.raw.node_id()));
            if concrete.class_type(ctx.ast) == ClassType::ClassDeclaration {
                walk_mut_class(concrete, traverser, ctx)
            } else {
                walk_mut_expr(Key::new(Expr(node.raw.node_id())), traverser, ctx)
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
            walk_mut_expr(Key::new(Expr(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsFunction => {
            walk_mut_ts_function(Key::new(TsFunction(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsInterfaceDeclaration => walk_mut_ts_interface_declaration(
            Key::new(TsInterfaceDeclaration(node.raw.node_id())),
            traverser,
            ctx,
        ),
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_export_default_declaration_kind(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_super<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, Super>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_super(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_super(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_this_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ThisExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_this_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_this_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_string_literal<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, StringLiteral>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_string_literal(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_string_literal(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_numeric_literal<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, NumericLiteral>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_numeric_literal(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_numeric_literal(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_big_int_literal<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, BigIntLiteral>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_big_int_literal(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_big_int_literal(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_boolean_literal<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, BooleanLiteral>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_boolean_literal(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_boolean_literal(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_null_literal<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, NullLiteral>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_null_literal(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_null_literal(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_reg_exp_literal<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, RegExpLiteral>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_reg_exp_literal(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_reg_exp_literal(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_template_literal<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TemplateLiteral>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_template_literal(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.quasis(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_quasis(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.expressions(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_expressions(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_template_literal(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_template_element<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TemplateElement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_template_element(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_template_element(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_identifier_reference<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, IdentifierReference>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_identifier_reference(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_identifier_reference(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_private_identifier<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, PrivateIdentifier>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_private_identifier(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_private_identifier(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_binding_identifier<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, BindingIdentifier>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_binding_identifier(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_binding_identifier(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_identifier_name<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, IdentifierName>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_identifier_name(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_identifier_name(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_label_identifier<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, LabelIdentifier>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_label_identifier(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_label_identifier(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_assignment_pattern<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, AssignmentPattern>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_assignment_pattern(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.left(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_left(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.right(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_right(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_assignment_pattern(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_binding_rest_element<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, BindingRestElement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_binding_rest_element(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.argument(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_argument(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_binding_rest_element(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_array_pattern<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ArrayPattern>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_array_pattern(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.elements(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_elements(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.rest(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_rest(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_array_pattern(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_object_pattern<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ObjectPattern>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_object_pattern(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.properties(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_properties(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.rest(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_rest(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_object_pattern(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_binding_property<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, BindingProperty>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_binding_property(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.key(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_key(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.value(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_value(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_binding_property(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_binary_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, BinaryExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_binary_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.left(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_left(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.right(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_right(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_binary_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_logical_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, LogicalExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_logical_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.left(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_left(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.right(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_right(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_logical_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_conditional_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ConditionalExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_conditional_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.test(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_test(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.consequent(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_consequent(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.alternate(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_alternate(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_conditional_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_unary_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, UnaryExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_unary_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.argument(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_argument(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_unary_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_update_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, UpdateExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_update_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.argument(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_argument(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_update_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_assignment_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, AssignmentExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_assignment_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.left(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_left(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.right(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_right(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_assignment_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_variable_declaration<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, VariableDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_variable_declaration(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.declarators(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_declarators(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_variable_declaration(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_variable_declarator<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, VariableDeclarator>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_variable_declarator(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.id(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_id(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_annotation(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_annotation(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.init(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_init(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_variable_declarator(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_if_statement<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, IfStatement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_if_statement(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.test(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_test(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.consequent(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_consequent(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.alternate(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_alternate(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_if_statement(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_switch_statement<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, SwitchStatement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_switch_statement(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.discriminant(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_discriminant(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.cases(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_cases(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_switch_statement(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_switch_case<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, SwitchCase>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_switch_case(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.test(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_test(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.consequent(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_consequent(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_switch_case(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_for_statement<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ForStatement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_for_statement(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.init(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_init(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.test(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_test(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.update(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_update(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.body(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_body(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_for_statement(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_for_in_statement<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ForInStatement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_for_in_statement(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.left(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_left(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.right(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_right(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.body(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_body(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_for_in_statement(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_for_of_statement<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ForOfStatement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_for_of_statement(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.left(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_left(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.right(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_right(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.body(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_body(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_for_of_statement(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_try_statement<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TryStatement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_try_statement(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.block(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_block(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.handler(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_handler(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.finalizer(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_finalizer(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_try_statement(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_catch_clause<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, CatchClause>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_catch_clause(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.param(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_param(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_annotation(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_annotation(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.body(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_body(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_catch_clause(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_break_statement<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, BreakStatement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_break_statement(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.label(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_label(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_break_statement(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_continue_statement<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ContinueStatement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_continue_statement(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.label(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_label(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_continue_statement(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_labeled_statement<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, LabeledStatement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_labeled_statement(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.label(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_label(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.body(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_body(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_labeled_statement(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_expression_statement<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ExpressionStatement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_expression_statement(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.expression(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_expression(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_expression_statement(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_return_statement<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ReturnStatement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_return_statement(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.argument(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_argument(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_return_statement(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_throw_statement<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ThrowStatement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_throw_statement(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.argument(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_argument(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_throw_statement(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_debugger_statement<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, DebuggerStatement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_debugger_statement(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_debugger_statement(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_empty_statement<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, EmptyStatement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_empty_statement(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_empty_statement(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_directive<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, Directive>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_directive(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.expression(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_expression(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_directive(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_decorator<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, Decorator>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_decorator(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.expression(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_expression(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_decorator(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_class<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, Class>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_class(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.decorators(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_decorators(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.id(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_id(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_parameters(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_parameters(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.super_class(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_super_class(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.super_type_arguments(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_super_type_arguments(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.implements(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_implements(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.body(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_body(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_class(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_class_body<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ClassBody>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_class_body(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.body(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_body(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_class_body(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_method_definition<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, MethodDefinition>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_method_definition(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.decorators(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_decorators(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.key(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_key(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.value(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_value(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_method_definition(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_property_definition<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, PropertyDefinition>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_property_definition(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.decorators(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_decorators(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.key(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_key(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_annotation(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_annotation(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.value(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_value(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_property_definition(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_static_block<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, StaticBlock>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_static_block(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.body(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_body(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_static_block(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_function<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, Function>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_function(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.id(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_id(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_parameters(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_parameters(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.this_param(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_this_param(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.params(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_params(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.return_type(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_return_type(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.body(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_body(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_function(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_function_body<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, FunctionBody>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_function_body(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.directives(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_directives(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.body(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_body(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_function_body(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_block_statement<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, BlockStatement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_block_statement(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.body(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_body(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_block_statement(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_while_statement<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, WhileStatement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_while_statement(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.test(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_test(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.body(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_body(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_while_statement(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_do_while_statement<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, DoWhileStatement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_do_while_statement(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.body(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_body(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.test(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_test(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_do_while_statement(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_with_statement<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, WithStatement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_with_statement(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.object(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_object(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.body(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_body(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_with_statement(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_formal_parameters<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, FormalParameters>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_formal_parameters(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.items(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_items(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.rest(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_rest(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_formal_parameters(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_formal_parameter<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, FormalParameter>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_formal_parameter(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.decorators(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_decorators(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.pattern(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_pattern(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_annotation(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_annotation(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.initializer(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_initializer(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_formal_parameter(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_formal_parameter_rest<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, FormalParameterRest>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_formal_parameter_rest(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.decorators(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_decorators(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.argument(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_argument(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_annotation(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_annotation(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_formal_parameter_rest(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_array_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ArrayExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_array_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.elements(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_elements(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_array_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_object_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ObjectExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_object_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.properties(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_properties(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_object_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_spread_element<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, SpreadElement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_spread_element(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.argument(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_argument(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_spread_element(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_object_property<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ObjectProperty>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_object_property(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.key(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_key(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.value(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_value(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_object_property(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_parenthesized_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ParenthesizedExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_parenthesized_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.expression(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_expression(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_parenthesized_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_arrow_function_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ArrowFunctionExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_arrow_function_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.type_parameters(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_parameters(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.params(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_params(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.return_type(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_return_type(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.body(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_body(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_arrow_function_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_sequence_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, SequenceExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_sequence_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.expressions(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_expressions(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_sequence_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_member_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, MemberExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_member_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.object(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_object(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.property(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_property(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_member_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_call_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, CallExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_call_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.callee(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_callee(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_arguments(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_arguments(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.arguments(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_arguments(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_call_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_chain_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ChainExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_chain_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.expression(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_expression(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_chain_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_tagged_template_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TaggedTemplateExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_tagged_template_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.tag(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_tag(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_arguments(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_arguments(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.quasi(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_quasi(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_tagged_template_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_new_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, NewExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_new_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.callee(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_callee(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_arguments(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_arguments(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.arguments(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_arguments(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_new_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_await_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, AwaitExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_await_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.argument(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_argument(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_await_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_yield_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, YieldExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_yield_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.argument(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_argument(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_yield_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_meta_property<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, MetaProperty>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_meta_property(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.meta(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_meta(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.property(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_property(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_meta_property(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_import_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ImportExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_import_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.source(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_source(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.options(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_options(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_import_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_import_declaration<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ImportDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_import_declaration(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.specifiers(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_specifiers(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.source(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_source(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.attributes(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_attributes(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_import_declaration(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_import_specifier<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ImportSpecifier>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_import_specifier(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.imported(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_imported(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.local(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_local(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_import_specifier(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_import_default_specifier<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ImportDefaultSpecifier>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_import_default_specifier(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.local(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_local(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_import_default_specifier(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_import_namespace_specifier<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ImportNamespaceSpecifier>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_import_namespace_specifier(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.local(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_local(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_import_namespace_specifier(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_import_attribute<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ImportAttribute>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_import_attribute(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.key(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_key(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.value(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_value(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_import_attribute(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_export_named_declaration<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ExportNamedDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_export_named_declaration(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.declaration(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_declaration(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.specifiers(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_specifiers(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.source(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_source(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.attributes(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_attributes(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_export_named_declaration(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_export_default_declaration<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ExportDefaultDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_export_default_declaration(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.declaration(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_declaration(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_export_default_declaration(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_export_all_declaration<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ExportAllDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_export_all_declaration(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.exported(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_exported(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.source(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_source(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.attributes(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_attributes(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_export_all_declaration(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_export_specifier<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, ExportSpecifier>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_export_specifier(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.local(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_local(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.exported(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_exported(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_export_specifier(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_hashbang<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, Hashbang>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_hashbang(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_hashbang(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_type<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsType>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    if !T::VISIT_TS_TYPES {
        return WalkMut::Continue;
    }
    match traverser.enter_ts_type(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::TsAnyKeyword => {
            walk_mut_ts_any_keyword(Key::new(TsAnyKeyword(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsUnknownKeyword => walk_mut_ts_unknown_keyword(
            Key::new(TsUnknownKeyword(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsNeverKeyword => {
            walk_mut_ts_never_keyword(Key::new(TsNeverKeyword(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsVoidKeyword => {
            walk_mut_ts_void_keyword(Key::new(TsVoidKeyword(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsNullKeyword => {
            walk_mut_ts_null_keyword(Key::new(TsNullKeyword(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsUndefinedKeyword => walk_mut_ts_undefined_keyword(
            Key::new(TsUndefinedKeyword(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsStringKeyword => walk_mut_ts_string_keyword(
            Key::new(TsStringKeyword(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsNumberKeyword => walk_mut_ts_number_keyword(
            Key::new(TsNumberKeyword(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsBigIntKeyword => walk_mut_ts_big_int_keyword(
            Key::new(TsBigIntKeyword(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsBooleanKeyword => walk_mut_ts_boolean_keyword(
            Key::new(TsBooleanKeyword(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsSymbolKeyword => walk_mut_ts_symbol_keyword(
            Key::new(TsSymbolKeyword(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsObjectKeyword => walk_mut_ts_object_keyword(
            Key::new(TsObjectKeyword(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsIntrinsicKeyword => walk_mut_ts_intrinsic_keyword(
            Key::new(TsIntrinsicKeyword(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsThisType => {
            walk_mut_ts_this_type(Key::new(TsThisType(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsTypeReference => walk_mut_ts_type_reference(
            Key::new(TsTypeReference(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsTypeQuery => {
            walk_mut_ts_type_query(Key::new(TsTypeQuery(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsImportType => {
            walk_mut_ts_import_type(Key::new(TsImportType(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsLiteralType => {
            walk_mut_ts_literal_type(Key::new(TsLiteralType(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsTemplateLiteralType => walk_mut_ts_template_literal_type(
            Key::new(TsTemplateLiteralType(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsArrayType => {
            walk_mut_ts_array_type(Key::new(TsArrayType(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsIndexedAccessType => walk_mut_ts_indexed_access_type(
            Key::new(TsIndexedAccessType(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsTupleType => {
            walk_mut_ts_tuple_type(Key::new(TsTupleType(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsOptionalType => {
            walk_mut_ts_optional_type(Key::new(TsOptionalType(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsRestType => {
            walk_mut_ts_rest_type(Key::new(TsRestType(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsJsDocNullableType => walk_mut_ts_js_doc_nullable_type(
            Key::new(TsJsDocNullableType(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsJsDocNonNullableType => walk_mut_ts_js_doc_non_nullable_type(
            Key::new(TsJsDocNonNullableType(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsJsDocUnknownType => walk_mut_ts_js_doc_unknown_type(
            Key::new(TsJsDocUnknownType(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsUnionType => {
            walk_mut_ts_union_type(Key::new(TsUnionType(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsIntersectionType => walk_mut_ts_intersection_type(
            Key::new(TsIntersectionType(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsConditionalType => walk_mut_ts_conditional_type(
            Key::new(TsConditionalType(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsInferType => {
            walk_mut_ts_infer_type(Key::new(TsInferType(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsTypeOperator => {
            walk_mut_ts_type_operator(Key::new(TsTypeOperator(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsParenthesizedType => walk_mut_ts_parenthesized_type(
            Key::new(TsParenthesizedType(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsFunctionType => {
            walk_mut_ts_function_type(Key::new(TsFunctionType(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsConstructorType => walk_mut_ts_constructor_type(
            Key::new(TsConstructorType(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsTypePredicate => walk_mut_ts_type_predicate(
            Key::new(TsTypePredicate(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsTypeLiteral => {
            walk_mut_ts_type_literal(Key::new(TsTypeLiteral(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsMappedType => {
            walk_mut_ts_mapped_type(Key::new(TsMappedType(node.raw.node_id())), traverser, ctx)
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_ts_type(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_type_name<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsTypeName>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_type_name(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::IdentifierReference => walk_mut_identifier_reference(
            Key::new(IdentifierReference(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsQualifiedName => walk_mut_ts_qualified_name(
            Key::new(TsQualifiedName(node.raw.node_id())),
            traverser,
            ctx,
        ),
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_ts_type_name(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_qualified_name_left<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsQualifiedNameLeft>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_qualified_name_left(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::IdentifierReference => walk_mut_identifier_reference(
            Key::new(IdentifierReference(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::IdentifierName => {
            walk_mut_identifier_name(Key::new(IdentifierName(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::BindingIdentifier => walk_mut_binding_identifier(
            Key::new(BindingIdentifier(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::ThisExpression => {
            walk_mut_this_expression(Key::new(ThisExpression(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsQualifiedName => walk_mut_ts_qualified_name(
            Key::new(TsQualifiedName(node.raw.node_id())),
            traverser,
            ctx,
        ),
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_ts_qualified_name_left(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_import_type_qualifier<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsImportTypeQualifier>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_import_type_qualifier(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::IdentifierName => {
            walk_mut_identifier_name(Key::new(IdentifierName(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsQualifiedName => walk_mut_ts_qualified_name(
            Key::new(TsQualifiedName(node.raw.node_id())),
            traverser,
            ctx,
        ),
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_ts_import_type_qualifier(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_type_query_expr_name<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsTypeQueryExprName>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_type_query_expr_name(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::IdentifierReference | NodeKind::TsQualifiedName => {
            walk_mut_ts_type_name(Key::new(TsTypeName(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::ThisExpression => {
            walk_mut_this_expression(Key::new(ThisExpression(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsImportType => {
            walk_mut_ts_import_type(Key::new(TsImportType(node.raw.node_id())), traverser, ctx)
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_ts_type_query_expr_name(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_literal<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsLiteral>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_literal(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::StringLiteral => {
            walk_mut_string_literal(Key::new(StringLiteral(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::NumericLiteral => {
            walk_mut_numeric_literal(Key::new(NumericLiteral(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::BigIntLiteral => {
            walk_mut_big_int_literal(Key::new(BigIntLiteral(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::BooleanLiteral => {
            walk_mut_boolean_literal(Key::new(BooleanLiteral(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TemplateLiteral => walk_mut_template_literal(
            Key::new(TemplateLiteral(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::UnaryExpression => walk_mut_unary_expression(
            Key::new(UnaryExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_ts_literal(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_tuple_element<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsTupleElement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_tuple_element(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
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
            walk_mut_ts_type(Key::new(TsType(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsNamedTupleMember => walk_mut_ts_named_tuple_member(
            Key::new(TsNamedTupleMember(node.raw.node_id())),
            traverser,
            ctx,
        ),
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_ts_tuple_element(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_type_element<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsTypeElement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_type_element(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::TsPropertySignature => walk_mut_ts_property_signature(
            Key::new(TsPropertySignature(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsMethodSignature => walk_mut_ts_method_signature(
            Key::new(TsMethodSignature(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsCallSignatureDeclaration => walk_mut_ts_call_signature_declaration(
            Key::new(TsCallSignatureDeclaration(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsConstructSignatureDeclaration => walk_mut_ts_construct_signature_declaration(
            Key::new(TsConstructSignatureDeclaration(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::TsIndexSignature => walk_mut_ts_index_signature(
            Key::new(TsIndexSignature(node.raw.node_id())),
            traverser,
            ctx,
        ),
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_ts_type_element(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_type_predicate_name<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsTypePredicateName>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_type_predicate_name(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::IdentifierName => {
            walk_mut_identifier_name(Key::new(IdentifierName(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsThisType => {
            walk_mut_ts_this_type(Key::new(TsThisType(node.raw.node_id())), traverser, ctx)
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_ts_type_predicate_name(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_enum_member_name<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsEnumMemberName>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_enum_member_name(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::IdentifierName => {
            walk_mut_identifier_name(Key::new(IdentifierName(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::StringLiteral => {
            walk_mut_string_literal(Key::new(StringLiteral(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TemplateLiteral => walk_mut_template_literal(
            Key::new(TemplateLiteral(node.raw.node_id())),
            traverser,
            ctx,
        ),
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_ts_enum_member_name(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_module_name<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsModuleName>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_module_name(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::BindingIdentifier => walk_mut_binding_identifier(
            Key::new(BindingIdentifier(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::StringLiteral => {
            walk_mut_string_literal(Key::new(StringLiteral(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsQualifiedName => walk_mut_ts_qualified_name(
            Key::new(TsQualifiedName(node.raw.node_id())),
            traverser,
            ctx,
        ),
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_ts_module_name(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_module_body<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsModuleBody>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_module_body(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::TsModuleBlock => {
            walk_mut_ts_module_block(Key::new(TsModuleBlock(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsModuleDeclaration => walk_mut_ts_module_declaration(
            Key::new(TsModuleDeclaration(node.raw.node_id())),
            traverser,
            ctx,
        ),
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_ts_module_body(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_module_reference<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsModuleReference>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_module_reference(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::IdentifierReference | NodeKind::TsQualifiedName => {
            walk_mut_ts_type_name(Key::new(TsTypeName(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::TsExternalModuleReference => walk_mut_ts_external_module_reference(
            Key::new(TsExternalModuleReference(node.raw.node_id())),
            traverser,
            ctx,
        ),
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_ts_module_reference(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_function<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsFunction>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_function(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.id(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_id(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_parameters(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_parameters(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.this_param(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_this_param(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.params(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_params(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.return_type(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_return_type(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_function(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_method_definition<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsMethodDefinition>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_method_definition(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.decorators(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_decorators(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.key(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_key(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.value(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_value(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_method_definition(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_type_annotation<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsTypeAnnotation>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    if !T::VISIT_TS_TYPES {
        return WalkMut::Continue;
    }
    match traverser.enter_ts_type_annotation(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.type_annotation(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_annotation(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_type_annotation(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_any_keyword<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsAnyKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_any_keyword(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_ts_any_keyword(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_unknown_keyword<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsUnknownKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_unknown_keyword(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_ts_unknown_keyword(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_never_keyword<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsNeverKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_never_keyword(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_ts_never_keyword(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_void_keyword<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsVoidKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_void_keyword(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_ts_void_keyword(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_null_keyword<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsNullKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_null_keyword(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_ts_null_keyword(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_undefined_keyword<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsUndefinedKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_undefined_keyword(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_ts_undefined_keyword(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_string_keyword<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsStringKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_string_keyword(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_ts_string_keyword(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_number_keyword<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsNumberKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_number_keyword(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_ts_number_keyword(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_big_int_keyword<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsBigIntKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_big_int_keyword(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_ts_big_int_keyword(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_boolean_keyword<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsBooleanKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_boolean_keyword(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_ts_boolean_keyword(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_symbol_keyword<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsSymbolKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_symbol_keyword(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_ts_symbol_keyword(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_object_keyword<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsObjectKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_object_keyword(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_ts_object_keyword(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_intrinsic_keyword<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsIntrinsicKeyword>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_intrinsic_keyword(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_ts_intrinsic_keyword(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_this_type<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsThisType>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_this_type(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_ts_this_type(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_type_reference<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsTypeReference>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_type_reference(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.type_name(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_name(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_arguments(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_arguments(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_type_reference(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_qualified_name<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsQualifiedName>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_qualified_name(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.left(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_left(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.right(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_right(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_qualified_name(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_type_query<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsTypeQuery>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_type_query(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.expr_name(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_expr_name(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_arguments(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_arguments(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_type_query(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_import_type<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsImportType>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_import_type(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.source(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_source(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.options(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_options(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.qualifier(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_qualifier(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_arguments(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_arguments(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_import_type(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_type_parameter<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsTypeParameter>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_type_parameter(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.name(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_name(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.constraint(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_constraint(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.default(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_default(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_type_parameter(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_type_parameter_declaration<
    'a,
    'id,
    State,
    T: ?Sized + TraverseMut<'a, 'id, State>,
>(
    node: Key<'id, TsTypeParameterDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    if !T::VISIT_TS_TYPES {
        return WalkMut::Continue;
    }
    match traverser.enter_ts_type_parameter_declaration(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.params(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_params(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_type_parameter_declaration(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_type_parameter_instantiation<
    'a,
    'id,
    State,
    T: ?Sized + TraverseMut<'a, 'id, State>,
>(
    node: Key<'id, TsTypeParameterInstantiation>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    if !T::VISIT_TS_TYPES {
        return WalkMut::Continue;
    }
    match traverser.enter_ts_type_parameter_instantiation(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.params(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_params(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_type_parameter_instantiation(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_literal_type<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsLiteralType>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_literal_type(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.literal(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_literal(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_literal_type(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_template_literal_type<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsTemplateLiteralType>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_template_literal_type(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.quasis(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_quasis(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.types(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_types(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_template_literal_type(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_array_type<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsArrayType>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_array_type(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.element_type(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_element_type(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_array_type(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_indexed_access_type<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsIndexedAccessType>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_indexed_access_type(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.object_type(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_object_type(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.index_type(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_index_type(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_indexed_access_type(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_tuple_type<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsTupleType>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_tuple_type(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.element_types(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_element_types(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_tuple_type(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_named_tuple_member<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsNamedTupleMember>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_named_tuple_member(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.label(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_label(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.element_type(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_element_type(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_named_tuple_member(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_optional_type<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsOptionalType>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_optional_type(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.type_annotation(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_annotation(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_optional_type(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_rest_type<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsRestType>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_rest_type(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.type_annotation(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_annotation(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_rest_type(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_js_doc_nullable_type<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsJsDocNullableType>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_js_doc_nullable_type(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.type_annotation(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_annotation(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_js_doc_nullable_type(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_js_doc_non_nullable_type<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsJsDocNonNullableType>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_js_doc_non_nullable_type(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.type_annotation(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_annotation(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_js_doc_non_nullable_type(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_js_doc_unknown_type<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsJsDocUnknownType>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_js_doc_unknown_type(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_ts_js_doc_unknown_type(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_union_type<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsUnionType>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_union_type(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.types(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_types(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_union_type(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_intersection_type<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsIntersectionType>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_intersection_type(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.types(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_types(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_intersection_type(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_conditional_type<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsConditionalType>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_conditional_type(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.check_type(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_check_type(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.extends_type(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_extends_type(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.true_type(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_true_type(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.false_type(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_false_type(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_conditional_type(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_infer_type<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsInferType>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_infer_type(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.type_parameter(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_parameter(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_infer_type(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_type_operator<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsTypeOperator>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_type_operator(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.type_annotation(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_annotation(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_type_operator(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_parenthesized_type<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsParenthesizedType>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_parenthesized_type(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.type_annotation(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_annotation(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_parenthesized_type(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_function_type<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsFunctionType>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_function_type(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.type_parameters(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_parameters(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.this_param(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_this_param(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.params(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_params(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.return_type(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_return_type(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_function_type(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_constructor_type<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsConstructorType>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_constructor_type(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.type_parameters(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_parameters(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.params(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_params(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.return_type(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_return_type(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_constructor_type(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_type_predicate<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsTypePredicate>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_type_predicate(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.parameter_name(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_parameter_name(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_annotation(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_annotation(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_type_predicate(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_type_literal<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsTypeLiteral>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_type_literal(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.members(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_members(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_type_literal(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_mapped_type<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsMappedType>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_mapped_type(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.key(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_key(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.constraint(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_constraint(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.name_type(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_name_type(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_annotation(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_annotation(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_mapped_type(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_property_signature<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsPropertySignature>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_property_signature(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.key(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_key(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_annotation(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_annotation(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_property_signature(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_method_signature<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsMethodSignature>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_method_signature(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.key(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_key(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_parameters(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_parameters(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.this_param(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_this_param(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.params(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_params(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.return_type(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_return_type(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_method_signature(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_call_signature_declaration<
    'a,
    'id,
    State,
    T: ?Sized + TraverseMut<'a, 'id, State>,
>(
    node: Key<'id, TsCallSignatureDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_call_signature_declaration(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.type_parameters(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_parameters(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.this_param(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_this_param(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.params(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_params(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.return_type(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_return_type(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_call_signature_declaration(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_construct_signature_declaration<
    'a,
    'id,
    State,
    T: ?Sized + TraverseMut<'a, 'id, State>,
>(
    node: Key<'id, TsConstructSignatureDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_construct_signature_declaration(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.type_parameters(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_parameters(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.params(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_params(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.return_type(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_return_type(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_construct_signature_declaration(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_index_signature<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsIndexSignature>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    if !T::VISIT_TS_TYPES {
        return WalkMut::Continue;
    }
    match traverser.enter_ts_index_signature(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.parameters(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_parameters(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_annotation(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_annotation(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_index_signature(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_type_alias_declaration<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsTypeAliasDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    if !T::VISIT_TS_TYPES {
        return WalkMut::Continue;
    }
    match traverser.enter_ts_type_alias_declaration(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.id(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_id(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_parameters(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_parameters(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_annotation(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_annotation(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_type_alias_declaration(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_interface_declaration<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsInterfaceDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    if !T::VISIT_TS_TYPES {
        return WalkMut::Continue;
    }
    match traverser.enter_ts_interface_declaration(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.id(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_id(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_parameters(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_parameters(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.extends(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_extends(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.body(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_body(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_interface_declaration(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_interface_body<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsInterfaceBody>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_interface_body(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.body(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_body(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_interface_body(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_interface_heritage<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsInterfaceHeritage>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_interface_heritage(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.expression(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_expression(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_arguments(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_arguments(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_interface_heritage(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_class_implements<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsClassImplements>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    if !T::VISIT_TS_TYPES {
        return WalkMut::Continue;
    }
    match traverser.enter_ts_class_implements(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.expression(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_expression(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_arguments(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_arguments(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_class_implements(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_enum_declaration<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsEnumDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_enum_declaration(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.id(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_id(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.body(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_body(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_enum_declaration(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_enum_body<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsEnumBody>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_enum_body(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.members(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_members(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_enum_body(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_enum_member<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsEnumMember>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_enum_member(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.id(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_id(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.initializer(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_initializer(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_enum_member(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_module_declaration<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsModuleDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_module_declaration(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.id(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_id(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.attributes(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_attributes(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.body(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_body(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_module_declaration(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_module_block<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsModuleBlock>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_module_block(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.directives(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_directives(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.body(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_body(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_module_block(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_global_declaration<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsGlobalDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    if !T::VISIT_TS_TYPES {
        return WalkMut::Continue;
    }
    match traverser.enter_ts_global_declaration(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.id(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_id(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.body(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_body(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_global_declaration(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_parameter_property<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsParameterProperty>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_parameter_property(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.decorators(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_decorators(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.parameter(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_parameter(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_parameter_property(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_this_parameter<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsThisParameter>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    if !T::VISIT_TS_TYPES {
        return WalkMut::Continue;
    }
    match traverser.enter_ts_this_parameter(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.type_annotation(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_annotation(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_this_parameter(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_as_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsAsExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_as_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.expression(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_expression(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_annotation(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_annotation(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_as_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_satisfies_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsSatisfiesExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_satisfies_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.expression(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_expression(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_annotation(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_annotation(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_satisfies_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_type_assertion<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsTypeAssertion>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_type_assertion(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.type_annotation(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_annotation(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.expression(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_expression(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_type_assertion(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_non_null_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsNonNullExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_non_null_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.expression(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_expression(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_non_null_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_instantiation_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsInstantiationExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_instantiation_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.expression(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_expression(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_arguments(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_arguments(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_instantiation_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_export_assignment<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, TsExportAssignment>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_export_assignment(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.expression(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_expression(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_export_assignment(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_namespace_export_declaration<
    'a,
    'id,
    State,
    T: ?Sized + TraverseMut<'a, 'id, State>,
>(
    node: Key<'id, TsNamespaceExportDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    if !T::VISIT_TS_TYPES {
        return WalkMut::Continue;
    }
    match traverser.enter_ts_namespace_export_declaration(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.id(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_id(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_namespace_export_declaration(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_import_equals_declaration<
    'a,
    'id,
    State,
    T: ?Sized + TraverseMut<'a, 'id, State>,
>(
    node: Key<'id, TsImportEqualsDeclaration>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_import_equals_declaration(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.id(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_id(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.module_reference(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_module_reference(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_import_equals_declaration(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_external_module_reference<
    'a,
    'id,
    State,
    T: ?Sized + TraverseMut<'a, 'id, State>,
>(
    node: Key<'id, TsExternalModuleReference>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_external_module_reference(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.expression(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_expression(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_external_module_reference(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_ts_index_signature_parameter<
    'a,
    'id,
    State,
    T: ?Sized + TraverseMut<'a, 'id, State>,
>(
    node: Key<'id, TsIndexSignatureParameter>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_ts_index_signature_parameter(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.name(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_name(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_annotation(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_annotation(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_ts_index_signature_parameter(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_jsx_element_name<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, JsxElementName>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_jsx_element_name(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::JsxIdentifier => {
            walk_mut_jsx_identifier(Key::new(JsxIdentifier(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::JsxNamespacedName => walk_mut_jsx_namespaced_name(
            Key::new(JsxNamespacedName(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::JsxMemberExpression => walk_mut_jsx_member_expression(
            Key::new(JsxMemberExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_jsx_element_name(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_jsx_member_expression_object<
    'a,
    'id,
    State,
    T: ?Sized + TraverseMut<'a, 'id, State>,
>(
    node: Key<'id, JsxMemberExpressionObject>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_jsx_member_expression_object(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::JsxIdentifier => {
            walk_mut_jsx_identifier(Key::new(JsxIdentifier(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::JsxMemberExpression => walk_mut_jsx_member_expression(
            Key::new(JsxMemberExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_jsx_member_expression_object(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_jsx_attribute_name<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, JsxAttributeName>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_jsx_attribute_name(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::JsxIdentifier => {
            walk_mut_jsx_identifier(Key::new(JsxIdentifier(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::JsxNamespacedName => walk_mut_jsx_namespaced_name(
            Key::new(JsxNamespacedName(node.raw.node_id())),
            traverser,
            ctx,
        ),
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_jsx_attribute_name(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_jsx_attribute_item<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, JsxAttributeItem>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_jsx_attribute_item(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::JsxAttribute => {
            walk_mut_jsx_attribute(Key::new(JsxAttribute(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::JsxSpreadAttribute => walk_mut_jsx_spread_attribute(
            Key::new(JsxSpreadAttribute(node.raw.node_id())),
            traverser,
            ctx,
        ),
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_jsx_attribute_item(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_jsx_attribute_value<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, JsxAttributeValue>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_jsx_attribute_value(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::StringLiteral => {
            walk_mut_string_literal(Key::new(StringLiteral(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::JsxExpressionContainer => walk_mut_jsx_expression_container(
            Key::new(JsxExpressionContainer(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::JsxElement => {
            walk_mut_jsx_element(Key::new(JsxElement(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::JsxFragment => {
            walk_mut_jsx_fragment(Key::new(JsxFragment(node.raw.node_id())), traverser, ctx)
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_jsx_attribute_value(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_jsx_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, JsxExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_jsx_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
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
            walk_mut_expr(Key::new(Expr(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::JsxEmptyExpression => walk_mut_jsx_empty_expression(
            Key::new(JsxEmptyExpression(node.raw.node_id())),
            traverser,
            ctx,
        ),
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_jsx_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_jsx_child<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, JsxChild>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_jsx_child(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = match match ctx.ast.node_kind(node.node_id()) {
        NodeKind::JsxText => {
            walk_mut_jsx_text(Key::new(JsxText(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::JsxExpressionContainer => walk_mut_jsx_expression_container(
            Key::new(JsxExpressionContainer(node.raw.node_id())),
            traverser,
            ctx,
        ),
        NodeKind::JsxSpreadChild => {
            walk_mut_jsx_spread_child(Key::new(JsxSpreadChild(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::JsxElement => {
            walk_mut_jsx_element(Key::new(JsxElement(node.raw.node_id())), traverser, ctx)
        }
        NodeKind::JsxFragment => {
            walk_mut_jsx_fragment(Key::new(JsxFragment(node.raw.node_id())), traverser, ctx)
        }
        _ => unsafe { std::hint::unreachable_unchecked() },
    } {
        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
        result => {
            std::hint::cold_path();
            return result;
        }
    };
    match traverser.exit_jsx_child(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_jsx_element<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, JsxElement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_jsx_element(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.opening_element(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_opening_element(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.children(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_children(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.closing_element(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_closing_element(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_jsx_element(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_jsx_opening_element<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, JsxOpeningElement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_jsx_opening_element(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.name(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_name(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.type_arguments(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_type_arguments(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.attributes(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_attributes(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_jsx_opening_element(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_jsx_closing_element<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, JsxClosingElement>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_jsx_closing_element(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.name(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_name(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_jsx_closing_element(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_jsx_fragment<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, JsxFragment>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_jsx_fragment(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.opening_fragment(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_opening_fragment(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.children(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_children(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.closing_fragment(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_closing_fragment(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_jsx_fragment(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_jsx_opening_fragment<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, JsxOpeningFragment>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_jsx_opening_fragment(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_jsx_opening_fragment(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_jsx_closing_fragment<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, JsxClosingFragment>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_jsx_closing_fragment(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_jsx_closing_fragment(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_jsx_identifier<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, JsxIdentifier>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_jsx_identifier(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_jsx_identifier(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_jsx_namespaced_name<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, JsxNamespacedName>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_jsx_namespaced_name(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.namespace(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_namespace(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.name(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_name(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_jsx_namespaced_name(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_jsx_member_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, JsxMemberExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_jsx_member_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.object(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_object(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(
            node.property(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_property(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_jsx_member_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_jsx_attribute<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, JsxAttribute>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_jsx_attribute(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(node.name(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_name(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        if traverse_mut_slot(node.value(ctx.ast), traverser, ctx, |ctx, replacement| {
            node.set_value(ctx.ast, replacement)
        }) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_jsx_attribute(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_jsx_spread_attribute<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, JsxSpreadAttribute>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_jsx_spread_attribute(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.argument(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_argument(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_jsx_spread_attribute(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_jsx_expression_container<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, JsxExpressionContainer>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_jsx_expression_container(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.expression(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_expression(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_jsx_expression_container(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_jsx_empty_expression<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, JsxEmptyExpression>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_jsx_empty_expression(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_jsx_empty_expression(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_jsx_text<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, JsxText>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_jsx_text(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = WalkMut::Continue;
    match traverser.exit_jsx_text(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
#[inline]
fn walk_mut_jsx_spread_child<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
    node: Key<'id, JsxSpreadChild>,
    traverser: &mut T,
    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
) -> WalkMut {
    match traverser.enter_jsx_spread_child(node, ctx) {
        TraverseAction::Continue => {}
        action => {
            std::hint::cold_path();
            return WalkMut::enter(action.map(Key::into_raw));
        }
    }
    let children = 'children: {
        if traverse_mut_slot(
            node.expression(ctx.ast),
            traverser,
            ctx,
            |ctx, replacement| node.set_expression(ctx.ast, replacement),
        ) {
            std::hint::cold_path();
            break 'children WalkMut::Stopped;
        }
        WalkMut::Continue
    };
    match traverser.exit_jsx_spread_child(node, ctx) {
        TraverseAction::Continue => children,
        action => {
            std::hint::cold_path();
            WalkMut::exit(action.map(Key::into_raw), children)
        }
    }
}
