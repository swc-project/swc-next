//! Builders for the final, output-only module shell. New names have been
//! reserved against source bindings, unresolved references and lowerings.
use swc_next_ecma_ast::{
    Argument, AssignmentOperator, AssignmentTarget, AstUtf8, AstWtf8, BindingIdentifier, DUMMY_SP,
    Directive, Expr, ObjectPropertyKind, PropertyKey, PropertyKind, SimpleAssignmentTarget, Stmt,
    StringLiteral, SubRange, VariableKind,
};

use crate::context::TransformCtx;

impl TransformCtx<'_, '_> {
    pub(super) fn read(&mut self, name: AstUtf8) -> Expr {
        self.ast.expr_identifier_reference(DUMMY_SP, name)
    }

    pub(super) fn ident(&mut self, name: &str) -> Expr {
        let name = self.ast.add_utf8(name);
        self.read(name)
    }

    pub(super) fn literal(&mut self, value: &str) -> StringLiteral {
        let value = self.ast.add_utf8(value);
        self.ast
            .string_literal(DUMMY_SP, value.into(), self.ast.empty_utf8())
    }

    pub(super) fn string(&mut self, value: &str) -> Expr {
        Expr::StringLiteral(self.literal(value))
    }

    pub(super) fn key_string(&mut self, value: AstWtf8) -> Expr {
        self.ast
            .expr_string_literal(DUMMY_SP, value, self.ast.empty_utf8())
    }

    pub(super) fn property(&mut self, base: Expr, key: AstWtf8) -> Expr {
        if let Some(text) = self.ast.get_wtf8(key).as_str()
            && let Some(first) = text.as_bytes().first()
            && !first.is_ascii_digit()
            && text
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$'))
        {
            return self.member(base, text);
        }
        let key = self.key_string(key);
        self.ast
            .expr_member_expression(DUMMY_SP, base, PropertyKey::Expr(key), true, false)
    }

    pub(super) fn object<const N: usize>(&mut self, fields: [(&str, Expr); N]) -> Expr {
        let properties = fields.map(|(name, value)| {
            let key = self.ast.add_utf8(name);
            let key = PropertyKey::IdentifierName(self.ast.identifier_name(DUMMY_SP, key));
            ObjectPropertyKind::ObjectProperty(self.ast.object_property(
                DUMMY_SP,
                key,
                value,
                PropertyKind::Init,
                false,
                false,
                false,
            ))
        });
        let properties = self.ast.add_sub_range(properties);
        self.ast.expr_object_expression(DUMMY_SP, properties)
    }

    pub(super) fn array(&mut self, values: Vec<Expr>) -> Expr {
        let nodes = values
            .into_iter()
            .map(|value| Some(Argument::Expr(value)))
            .collect::<Vec<_>>();
        let items = self.ast.add_sub_range(nodes);
        self.ast.expr_array_expression(DUMMY_SP, items)
    }

    pub(super) fn invoke(&mut self, callee: Expr, args: impl IntoIterator<Item = Expr>) -> Expr {
        let args = args.into_iter().map(Argument::Expr).collect::<Vec<_>>();
        let args = self.ast.add_sub_range(args);
        self.ast
            .expr_call_expression(DUMMY_SP, callee, None, args, false)
    }

    pub(super) fn statement(&mut self, value: Expr) -> Stmt {
        self.ast.stmt_expression_statement(DUMMY_SP, value)
    }

    pub(super) fn assign_to(&mut self, target: Expr, value: Expr) -> Expr {
        let left = match self.ast.expr_data(target) {
            swc_next_ecma_ast::ExprData::MemberExpression(member) => {
                SimpleAssignmentTarget::MemberExpression(member)
            }
            swc_next_ecma_ast::ExprData::IdentifierReference(id) => {
                SimpleAssignmentTarget::IdentifierReference(id)
            }
            _ => unreachable!("module assignment target"),
        };
        let left = AssignmentTarget::SimpleAssignmentTarget(left);
        self.ast
            .expr_assignment_expression(DUMMY_SP, left, value, AssignmentOperator::Assign)
    }

    pub(super) fn constant(&mut self, id: AstUtf8, value: Expr) -> Stmt {
        let binding = self.ast.binding_identifier(DUMMY_SP, id);
        self.binding_statement(VariableKind::Const, binding, Some(value))
    }

    pub(super) fn fresh(&mut self, base: &str) -> BindingIdentifier {
        let name = self.generate_name(base, 2);
        self.ast.binding_identifier(DUMMY_SP, name)
    }

    pub(super) fn factory(
        &mut self,
        parameters: impl IntoIterator<Item = AstUtf8>,
        directives: SubRange<Directive>,
        body: Vec<Stmt>,
    ) -> Expr {
        use swc_next_ecma_ast::{FormalParameterKind, FunctionType};
        let ids = parameters
            .into_iter()
            .map(|name| self.ast.binding_identifier(DUMMY_SP, name))
            .collect::<Vec<_>>();
        let params = self.parameters(FormalParameterKind::FormalParameters, ids, None);
        let stmts = self.ast.add_sub_range(body);
        let body = self.ast.function_body(DUMMY_SP, directives, stmts);
        self.ast.expr_function(
            DUMMY_SP,
            FunctionType::FunctionExpression,
            None,
            None,
            None,
            params,
            None,
            body,
            false,
            false,
        )
    }

    pub(super) fn strict(&mut self, directives: SubRange<Directive>) -> SubRange<Directive> {
        if directives.iter().any(|slot| {
            let directive = self.ast.get_node_in_sub_range(slot);
            self.ast.get_utf8(directive.value(self.ast)) == "use strict"
        }) {
            return directives;
        }
        let value = self.ast.add_utf8("use strict");
        let literal = self.literal("use strict");
        let strict = self.ast.directive(DUMMY_SP, literal, value);
        let mut result = Vec::with_capacity(directives.len() + 1);
        result.push(strict);
        result.extend(
            directives
                .iter()
                .map(|slot| self.ast.get_node_in_sub_range(slot)),
        );
        self.ast.add_sub_range(result)
    }
}
