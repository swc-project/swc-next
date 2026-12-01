//! TypeScript can rescan the two tokens in a left shift as the start of
//! a type argument containing a generic function type. Its type parameter
//! list can consume another binding (and its default) across a line break.

use swc_next_ecma_ast::{
    ArgumentData, ArrowFunctionBodyData, ArrowFunctionExpression, AssignmentOperator, Ast,
    BinaryOperator, BindingPatternData, CallExpression, ClassBody, DeclData, Expr, ExprData,
    FunctionBody, GetSpan, JsxElement, JsxFragment, StmtData, TsType, TsTypeAssertion, TsTypeData,
    TsTypeNameData, TsTypeParameterDeclaration, TsTypeParameterInstantiation, UnaryOperator,
    VariableDeclaration, Visit, VisitWith,
};

use super::super::{ExpressionOrType, StatementItem};
use super::StatementGap;
use crate::formatter::Formatter;
use crate::formatter::suppression::{ContentMode, ListPredecessor};

/// A bare shift count can leave a type parameter list open across several statements.
#[derive(Default)]
pub(in crate::formatter::statements) struct ShiftContinuation {
    open: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TypeParameterLookahead {
    Ends,
    Continues,
    ClosingAngle,
}

impl ShiftContinuation {
    pub(super) fn needs_terminator<'ast>(
        &mut self,
        gap: &StatementGap<'_, 'ast>,
        formatter: &Formatter<'ast, '_>,
        mode: ContentMode,
    ) -> bool {
        let Some(next) = gap.next else { return false };
        if !self.open
            && !matches!(gap.current.item.tail_syntax(formatter.ast),
                Some(ExpressionOrType::Expression(expr)) if formatter.ends_in_shift_parameter(expr, mode))
        {
            return false;
        }
        let lookahead =
            following_type_parameter(formatter, next.item, gap.following_mode(formatter, next));
        self.open = lookahead == TypeParameterLookahead::Continues;
        lookahead == TypeParameterLookahead::ClosingAngle
    }
}

fn following_type_parameter(
    formatter: &Formatter<'_, '_>,
    statement: StatementItem,
    mode: ContentMode,
) -> TypeParameterLookahead {
    use TypeParameterLookahead::*;
    let ast = formatter.ast;
    let StatementItem::Statement(statement) = statement else {
        return Ends;
    };
    match ast.stmt_data(statement) {
        StmtData::ExpressionStatement(node) => {
            let span = statement.span(ast);
            let expression = node.expression(ast);
            // Diagnostic frames can relocate an interior directive when they
            // release a pair. That operand's exact printed mode is unknown.
            if mode == ContentMode::Formatted
                && formatter.has_suppression
                && formatter.diagnostic_range_is_sensitive(span)
                && formatter.source_content_mode(span) == ContentMode::Verbatim
            {
                return expression_lookahead(formatter, expression, None);
            }
            let printed = expression_lookahead(formatter, expression, Some(mode));
            if printed == ClosingAngle
                || mode == ContentMode::Verbatim
                || !formatter.lint_line_intersects(span)
            {
                return printed;
            }
            // A covered statement may fall back to its source if flat printing
            // breaks the line. Either spelling can continue the parameter list.
            match expression_lookahead(formatter, expression, Some(ContentMode::Verbatim)) {
                Ends => printed,
                copied => copied,
            }
        }
        StmtData::Declaration(decl) => match ast.decl_data(decl) {
            DeclData::VariableDeclaration(decl) => variable_lookahead(formatter, decl, mode),
            DeclData::TsTypeAliasDeclaration(_) => Continues,
            _ => Ends,
        },
        _ => Ends,
    }
}

fn variable_lookahead(
    formatter: &Formatter<'_, '_>,
    decl: VariableDeclaration,
    mode: ContentMode,
) -> TypeParameterLookahead {
    use TypeParameterLookahead::*;
    let ast = formatter.ast;
    let mut items = decl
        .declarators(ast)
        .iter()
        .map(|id| ast.get_node_in_sub_range(id))
        .peekable();
    let mut previous = ListPredecessor::Opening(decl.span(ast).start);
    while let Some(binding) = items.next() {
        // A speculative type parameter accepts a constraint or a default after
        // its name. The annotation colon and definite marker end that grammar.
        if binding.type_annotation(ast).is_some()
            || binding.definite(ast)
            || !matches!(
                ast.binding_pattern_data(binding.id(ast)),
                BindingPatternData::BindingIdentifier(_)
            )
        {
            return Ends;
        }
        if let Some(init) = binding.init(ast) {
            let span = binding.span(ast);
            let (init, mode) = if mode == ContentMode::Verbatim || !formatter.has_suppression {
                (init, Some(mode))
            } else {
                let item = formatter.list_item_mode(
                    span,
                    previous,
                    items.peek().map(|item| item.span(ast)),
                    span.end,
                );
                formatter
                    .untyped_initializer_operand(binding, init, item)
                    .map_or((init, None), |(operand, mode)| (operand, Some(mode)))
            };
            let result = expression_lookahead(formatter, init, mode);
            if result != Continues {
                return result;
            }
        }
        previous = ListPredecessor::Item(binding.span(ast));
    }
    Continues
}

/// A simple name or default can extend the parameter list. A second
/// angle expression or a keyword operand can supply its closing token.
fn expression_lookahead(
    formatter: &Formatter<'_, '_>,
    mut expr: Expr,
    mut mode: Option<ContentMode>,
) -> TypeParameterLookahead {
    use TypeParameterLookahead::*;
    let ast = formatter.ast;
    // A copied root copies all descendants. A formatted root can contain a
    // separately protected operand whose own source parentheses survive.
    let mut nested_mode = mode.filter(|mode| {
        *mode == ContentMode::Verbatim
            || formatter.source_content_mode(expr.span(ast)) == ContentMode::Formatted
    });
    let mut tail = Continues;
    let mut may_have_angle = true;
    loop {
        let mut child_mode = nested_mode;
        expr = match ast.expr_data(expr) {
            ExprData::ParenthesizedExpression(node) => {
                if nested_mode.is_none() && mode == Some(ContentMode::Formatted) {
                    let content = formatter.expression_content(expr);
                    if content.expression != expr {
                        // A released source pair prints its content in the enclosing mode.
                        expr = content.expression;
                        continue;
                    }
                }
                node.expression(ast)
            }
            ExprData::AssignmentExpression(node)
                if node.operator(ast) == AssignmentOperator::Assign =>
            {
                if nested_mode.is_none()
                    && let Some((operand, printed)) = formatter.assignment_right_operand(node, mode)
                {
                    child_mode = Some(printed);
                    operand
                } else {
                    node.right(ast)
                }
            }
            ExprData::BinaryExpression(node) => {
                match node.operator(ast) {
                    BinaryOperator::GreaterThan
                        if may_have_angle
                            && operand_has_angle(ast, node.right(ast))
                            && mode.is_none_or(|mode| {
                                formatter.comparison_requires_fence(node, mode)
                            }) =>
                    {
                        return ClosingAngle;
                    }
                    BinaryOperator::LeftShift | BinaryOperator::LessThan => {
                        if may_have_angle && operand_has_angle(ast, node.right(ast)) {
                            return ClosingAngle;
                        }
                    }
                    // The same tokens can continue a union or intersection type.
                    BinaryOperator::BitwiseOr | BinaryOperator::BitwiseAnd => {}
                    _ => tail = Ends,
                }
                node.left(ast)
            }
            ExprData::UnaryExpression(node)
                if matches!(
                    node.operator(ast),
                    UnaryOperator::Typeof | UnaryOperator::Void | UnaryOperator::Delete
                ) =>
            {
                if node.operator(ast) == UnaryOperator::Typeof
                    && mode.is_some_and(|mode| formatter.prints_instantiated_type_query(node, mode))
                {
                    return tail;
                }
                if may_have_angle && operand_has_angle(ast, node.argument(ast)) {
                    return ClosingAngle;
                }
                // The search covered the whole operand, including nested unary expressions.
                may_have_angle = false;
                node.argument(ast)
            }
            ExprData::UnaryExpression(node) if node.operator(ast) == UnaryOperator::Negate => {
                node.argument(ast)
            }
            ExprData::MemberExpression(node) if !node.optional(ast) => node.object(ast),
            ExprData::TsNonNullExpression(node) => node.expression(ast),
            ExprData::TsAsExpression(node) => node.expression(ast),
            ExprData::TsSatisfiesExpression(node) => node.expression(ast),
            ExprData::CallExpression(node) if may_have_angle && !node.optional(ast) => {
                let callee = node.callee(ast);
                let callee = if mode == Some(ContentMode::Formatted)
                    && matches!(ast.expr_data(callee), ExprData::ParenthesizedExpression(_))
                {
                    formatter.expression_content(callee).expression
                } else {
                    callee
                };
                match ast.expr_data(callee) {
                    // A bare callee can be read as another type parameter. A
                    // following member or call cannot undo this earlier prefix.
                    ExprData::IdentifierReference(_) => {
                        return if call_arguments_have_angle(ast, node) {
                            ClosingAngle
                        } else {
                            Ends
                        };
                    }
                    ExprData::MemberExpression(_) | ExprData::CallExpression(_) => {
                        tail = Ends;
                        callee
                    }
                    _ => return Ends,
                }
            }
            ExprData::AwaitExpression(node) => {
                // In this speculative parse, the contextual await token can
                // precede the same runtime call prefix as a bare statement.
                tail = Ends;
                node.argument(ast)
            }
            ExprData::YieldExpression(node) => match node.argument(ast) {
                Some(argument) => argument,
                None => return tail,
            },
            // An arrow's return expression can spell a function type's return type.
            ExprData::ArrowFunctionExpression(node) => {
                match ast.arrow_function_body_data(node.body(ast)) {
                    ArrowFunctionBodyData::Expr(body) => {
                        if nested_mode.is_none() && mode == Some(ContentMode::Formatted) {
                            child_mode = formatter.concise_arrow_body_mode(node);
                        }
                        body
                    }
                    ArrowFunctionBodyData::FunctionBody(body)
                        if body.body(ast).is_empty() && body.directives(ast).is_empty() =>
                    {
                        return tail;
                    }
                    ArrowFunctionBodyData::FunctionBody(_) => return Ends,
                }
            }
            // Tuple and object literal types may also serve as defaults.
            ExprData::IdentifierReference(_)
            | ExprData::ArrayExpression(_)
            | ExprData::ObjectExpression(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::StringLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::TsInstantiationExpression(_) => return tail,
            _ => return Ends,
        };
        mode = child_mode;
        if mode == Some(ContentMode::Verbatim) {
            nested_mode = mode;
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AngleContext {
    Operand,
    CallArguments,
}

fn operand_has_angle(ast: &Ast<'_>, expr: Expr) -> bool {
    ClosingAngleSearch::new(ast, AngleContext::Operand).contains(expr)
}

fn call_arguments_have_angle(ast: &Ast<'_>, call: CallExpression) -> bool {
    let mut search = ClosingAngleSearch::new(ast, AngleContext::CallArguments);
    for id in call.arguments(ast).iter() {
        let argument = match ast.argument_data(ast.get_node_in_sub_range(id)) {
            ArgumentData::Expr(argument) => argument,
            ArgumentData::SpreadElement(node) => node.argument(ast),
        };
        if matches!(ast.expr_data(argument), ExprData::StringLiteral(_)) {
            // A quoted runtime argument ends this recovery path before any
            // later arguments can contribute a closing angle.
            return false;
        }
        if search.contains(argument) {
            return true;
        }
    }
    false
}

struct ClosingAngleSearch<'ast, 'source> {
    ast: &'ast Ast<'source>,
    context: AngleContext,
    pending: Vec<ExpressionOrType>,
    found: bool,
}

impl<'ast, 'source> ClosingAngleSearch<'ast, 'source> {
    fn new(ast: &'ast Ast<'source>, context: AngleContext) -> Self {
        Self {
            ast,
            context,
            pending: Vec::new(),
            found: false,
        }
    }

    /// Find a possible closer in syntax, skipping strings, comments and bodies.
    fn contains(&mut self, expr: Expr) -> bool {
        let mut node = ExpressionOrType::Expression(expr);
        loop {
            match node {
                ExpressionOrType::Expression(expr) => expr.visit_children_with(self),
                ExpressionOrType::Type(ty) => ty.visit_children_with(self),
            }
            if self.found {
                return true;
            }
            let Some(next) = self.pending.pop() else {
                return false;
            };
            node = next;
        }
    }

    fn visit_recovery_type_arguments(&mut self, mut node: TsTypeParameterInstantiation) {
        let mut has_outer_close = false;
        loop {
            let mut types = node.params(self.ast).iter();
            let Some(last) = types.next_back() else {
                return;
            };
            let last = self.ast.get_node_in_sub_range(last);
            let nested = match self.ast.ts_type_data(last) {
                TsTypeData::TsTypeReference(reference) => {
                    let nested = reference.type_arguments(self.ast);
                    if nested.is_some()
                        && matches!(
                            self.ast.ts_type_name_data(reference.type_name(self.ast)),
                            TsTypeNameData::TsQualifiedName(_)
                        )
                    {
                        // A qualified name can complete the recovery before
                        // the consecutive closing angles disambiguate it.
                        self.found = true;
                        return;
                    }
                    nested
                }
                _ => None,
            };
            if nested.is_none() && !has_outer_close {
                self.found = true;
                return;
            }
            // In a chain of closing angles, a following `>` prevents TS from
            // committing the speculative parse. An unrelated earlier angle
            // (for example `make<Box<T>, Box<U>>()`) can still close it.
            for ty in types {
                self.visit_ts_type(self.ast.get_node_in_sub_range(ty));
            }
            let Some(nested) = nested else {
                self.visit_ts_type(last);
                return;
            };
            has_outer_close = true;
            node = nested;
        }
    }
}

impl<'source> Visit<'source> for ClosingAngleSearch<'_, 'source> {
    fn ast(&self) -> &Ast<'source> {
        self.ast
    }

    // Long expression chains are handled iteratively by the binary printer.
    fn visit_expr(&mut self, expr: Expr) {
        self.pending.push(ExpressionOrType::Expression(expr));
    }
    fn visit_ts_type(&mut self, ty: TsType) {
        self.pending.push(ExpressionOrType::Type(ty));
    }

    fn visit_ts_type_parameter_instantiation(&mut self, node: TsTypeParameterInstantiation) {
        if self.context == AngleContext::CallArguments {
            self.visit_recovery_type_arguments(node);
        } else {
            self.found = true;
        }
    }
    fn visit_arrow_function_expression(&mut self, node: ArrowFunctionExpression) {
        if self.context == AngleContext::CallArguments {
            if let Some(parameters) = node.type_parameters(self.ast) {
                self.visit_ts_type_parameter_declaration(parameters);
            }
        } else {
            node.visit_children_with(self);
        }
    }
    fn visit_call_expression(&mut self, node: CallExpression) {
        if self.context == AngleContext::Operand || !node.optional(self.ast) {
            node.visit_children_with(self);
        }
    }
    fn visit_ts_type_parameter_declaration(&mut self, _: TsTypeParameterDeclaration) {
        self.found = true;
    }
    fn visit_ts_type_assertion(&mut self, _: TsTypeAssertion) {
        self.found = true;
    }
    fn visit_jsx_element(&mut self, _: JsxElement) {
        self.found = true;
    }
    fn visit_jsx_fragment(&mut self, _: JsxFragment) {
        self.found = true;
    }
    fn visit_function_body(&mut self, _: FunctionBody) {}
    fn visit_class_body(&mut self, _: ClassBody) {}
}
