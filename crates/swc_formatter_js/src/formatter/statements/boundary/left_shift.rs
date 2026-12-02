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
use swc_next_ecma_parser::TokenReader;

use super::super::{ExpressionOrType, StatementItem, StatementPrinting};
use super::StatementGap;
use crate::Semicolons;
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum ParameterPosition {
    Name,
    Default,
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
        let lookahead = following_type_parameter(
            formatter,
            next.item,
            gap.following_printing(formatter, next),
        );
        if formatter.options.semicolons == Semicolons::Always {
            // Only this ignored boundary is optional. A later sibling may print
            // verbatim without resolving the rest of the type-parameter list.
            return lookahead != TypeParameterLookahead::Ends;
        }
        self.open = lookahead == TypeParameterLookahead::Continues;
        lookahead == TypeParameterLookahead::ClosingAngle
    }
}

fn following_type_parameter(
    formatter: &Formatter<'_, '_>,
    statement: StatementItem,
    printing: StatementPrinting,
) -> TypeParameterLookahead {
    use TypeParameterLookahead::*;
    let ast = formatter.ast;
    let mode = printing.preferred_mode();
    let StatementItem::Statement(statement) = statement else {
        return Ends;
    };
    match ast.stmt_data(statement) {
        StmtData::ExpressionStatement(node) => {
            let span = statement.span(ast);
            let expression = node.expression(ast);
            let lookahead =
                |mode| expression_lookahead(formatter, expression, mode, ParameterPosition::Name);
            // Diagnostic frames can relocate an interior directive when they
            // release a pair. That operand's exact printed mode is unknown.
            if mode == ContentMode::Formatted
                && formatter.has_suppression
                && formatter.diagnostic_range_is_sensitive(span)
                && formatter.source_content_mode(span) == ContentMode::Verbatim
            {
                return lookahead(None);
            }
            let printed = lookahead(Some(mode));
            if printed == ClosingAngle || printing != StatementPrinting::FlatOrSource {
                return printed;
            }
            // A covered statement may fall back to its source if flat printing
            // breaks the line. Either spelling can continue the parameter list.
            match lookahead(Some(ContentMode::Verbatim)) {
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
            let result = expression_lookahead(formatter, init, mode, ParameterPosition::Default);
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
    mut position: ParameterPosition,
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
                position = ParameterPosition::Default;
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
                            && operand_has_angle(formatter, node.right(ast))
                            && mode.is_none_or(|mode| {
                                formatter.comparison_requires_fence(node, mode)
                            }) =>
                    {
                        return ClosingAngle;
                    }
                    BinaryOperator::LeftShift | BinaryOperator::LessThan => {
                        if may_have_angle && operand_has_angle(formatter, node.right(ast)) {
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
                if may_have_angle && operand_has_angle(formatter, node.argument(ast)) {
                    return ClosingAngle;
                }
                // The search covered the whole operand, including nested unary expressions.
                may_have_angle = false;
                node.argument(ast)
            }
            ExprData::UnaryExpression(node) if node.operator(ast) == UnaryOperator::Negate => {
                node.argument(ast)
            }
            ExprData::ChainExpression(node) => {
                tail = Ends;
                node.expression(ast)
            }
            ExprData::MemberExpression(node) => {
                if node.optional(ast) {
                    tail = Ends;
                }
                node.object(ast)
            }
            ExprData::TsNonNullExpression(node) => node.expression(ast),
            ExprData::TsAsExpression(node) => node.expression(ast),
            ExprData::TsSatisfiesExpression(node) => node.expression(ast),
            ExprData::CallExpression(node) if may_have_angle => {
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
                    ExprData::IdentifierReference(_) if !node.optional(ast) => {
                        return call_lookahead(formatter, node, mode, position);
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
                position = ParameterPosition::Name;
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
    CallArguments { canonical: bool },
}

fn operand_has_angle(formatter: &Formatter<'_, '_>, expr: Expr) -> bool {
    ClosingAngleSearch::new(formatter, AngleContext::Operand).contains(expr)
}

fn call_lookahead(
    formatter: &Formatter<'_, '_>,
    call: CallExpression,
    mode: Option<ContentMode>,
    position: ParameterPosition,
) -> TypeParameterLookahead {
    use TypeParameterLookahead::*;
    let ast = formatter.ast;
    let canonical = mode == Some(ContentMode::Formatted);
    // A default type reference consumes the callee's own type arguments.
    // After a parameter name, those same arguments start a fresh signature.
    if position == ParameterPosition::Name
        && let Some(arguments) = call.type_arguments(ast)
    {
        let lookahead =
            signature_type_arguments(formatter, arguments, SignatureParameters::Type, canonical);
        if lookahead != Continues {
            return lookahead;
        }
    }
    let mut search = ClosingAngleSearch::new(formatter, AngleContext::CallArguments { canonical });
    search.visit_call_arguments(call);
    if search.contains_pending() {
        ClosingAngle
    } else {
        Ends
    }
}

enum SignatureParameters {
    Type,
    Value,
}

/// In a recovered signature, a list of names either closes the type parameter
/// declaration or leaves its `>` for the enclosing type argument. A qualified
/// name instead ends the parameters and consumes its own arguments as a type.
fn signature_type_arguments(
    formatter: &Formatter<'_, '_>,
    mut arguments: TsTypeParameterInstantiation,
    parameters: SignatureParameters,
    canonical: bool,
) -> TypeParameterLookahead {
    use TypeParameterLookahead::*;
    let ast = formatter.ast;
    let mut closing = ClosingAngle;
    let mut after_names = Continues;
    'lists: loop {
        let mut params = arguments.params(ast).iter().peekable();
        while let Some(id) = params.next() {
            let ty = ast.get_node_in_sub_range(id);
            let (ty, postfix) = signature_argument_head(formatter, ty, canonical);
            match ast.ts_type_data(ty) {
                TsTypeData::TsTypeReference(reference) => {
                    if matches!(
                        ast.ts_type_name_data(reference.type_name(ast)),
                        TsTypeNameData::TsQualifiedName(_)
                    ) {
                        return closing;
                    }
                    if let Some(nested) = reference.type_arguments(ast) {
                        // A comma can follow a committed angle. Another closing
                        // angle or a postfix bracket rules it out.
                        after_names = closing;
                        closing = if !postfix && params.peek().is_some() {
                            ClosingAngle
                        } else {
                            Ends
                        };
                        arguments = nested;
                        continue 'lists;
                    }
                    if postfix {
                        return closing;
                    }
                }
                // The constraint after a name can be consumed as a type
                // parameter constraint. The conditional colon then ends recovery.
                TsTypeData::TsConditionalType(conditional)
                    if type_spells_parameter_names(ast, conditional.check_type(ast)) =>
                {
                    return Ends;
                }
                _ if postfix || !type_spells_parameter_names(ast, ty) => return closing,
                _ => {}
            }
        }
        return match parameters {
            SignatureParameters::Type => after_names,
            SignatureParameters::Value => closing,
        };
    }
}

// A generic reference before a bracket has a different successor from one
// immediately before the next comma or closing angle.
fn signature_argument_head(
    formatter: &Formatter<'_, '_>,
    mut ty: TsType,
    canonical: bool,
) -> (TsType, bool) {
    let ast = formatter.ast;
    let mut postfix = false;
    loop {
        ty = match ast.ts_type_data(ty) {
            TsTypeData::TsParenthesizedType(pair) if canonical => {
                let Some(child) = formatter.unparenthesized_type_argument(pair) else {
                    break;
                };
                child
            }
            TsTypeData::TsArrayType(array) => {
                postfix = true;
                array.element_type(ast)
            }
            TsTypeData::TsIndexedAccessType(index) => {
                postfix = true;
                index.object_type(ast)
            }
            _ => break,
        };
    }
    (ty, postfix)
}

fn type_spells_parameter_names(ast: &Ast<'_>, ty: TsType) -> bool {
    let span = ty.span(ast);
    let mut reader = TokenReader::new(ast.allocator(), ast.source(), ast.source_type());
    let mut position = span.start;
    while position < span.end {
        let Some(token) = reader.read(position) else {
            return false;
        };
        if !token.tag().is_identifier_candidate() {
            return false;
        }
        position = token.span().end;
    }
    true
}

struct ClosingAngleSearch<'fmt, 'ast, 'source> {
    formatter: &'fmt Formatter<'ast, 'source>,
    context: AngleContext,
    pending: Vec<ExpressionOrType>,
    found: bool,
}

impl<'fmt, 'ast, 'source> ClosingAngleSearch<'fmt, 'ast, 'source> {
    fn new(formatter: &'fmt Formatter<'ast, 'source>, context: AngleContext) -> Self {
        Self {
            formatter,
            context,
            pending: Vec::new(),
            found: false,
        }
    }

    /// Find a possible closer in syntax, skipping strings, comments and bodies.
    fn contains(&mut self, expr: Expr) -> bool {
        expr.visit_children_with(self);
        self.found || self.contains_pending()
    }

    fn contains_pending(&mut self) -> bool {
        while let Some(node) = self.pending.pop() {
            match node {
                ExpressionOrType::Expression(expr) => expr.visit_children_with(self),
                ExpressionOrType::Type(ty) => ty.visit_children_with(self),
            }
            if self.found {
                return true;
            }
        }
        false
    }

    fn visit_call_arguments(&mut self, call: CallExpression) {
        let ast = self.formatter.ast;
        for id in call.arguments(ast).iter() {
            let argument = match ast.argument_data(ast.get_node_in_sub_range(id)) {
                ArgumentData::Expr(argument) => argument,
                ArgumentData::SpreadElement(spread) => spread.argument(ast),
            };
            match ast.expr_data(argument) {
                ExprData::IdentifierReference(_) | ExprData::ThisExpression(_) => continue,
                ExprData::StringLiteral(_)
                | ExprData::NumericLiteral(_)
                | ExprData::BigIntLiteral(_)
                | ExprData::BooleanLiteral(_)
                | ExprData::NullLiteral(_)
                | ExprData::RegExpLiteral(_) => break,
                ExprData::TemplateLiteral(template) if template.expressions(ast).is_empty() => {
                    break;
                }
                _ => self.visit_expr(argument),
            }
            if ends_call_parameter_prefix(ast, argument) {
                break;
            }
        }
    }
}

// A closing call parenthesis or member dot ends recovery before the next
// comma. A computed property can also spell an array binding pattern.
fn ends_call_parameter_prefix(ast: &Ast<'_>, expr: Expr) -> bool {
    match ast.expr_data(expr) {
        ExprData::CallExpression(_) | ExprData::ChainExpression(_) => true,
        ExprData::MemberExpression(node) => !node.computed(ast),
        _ => false,
    }
}

impl<'source> Visit<'source> for ClosingAngleSearch<'_, '_, 'source> {
    fn ast(&self) -> &Ast<'source> {
        self.formatter.ast
    }

    // Long expression chains are handled iteratively by the binary printer.
    fn visit_expr(&mut self, expr: Expr) {
        self.pending.push(ExpressionOrType::Expression(expr));
    }
    fn visit_ts_type(&mut self, ty: TsType) {
        self.pending.push(ExpressionOrType::Type(ty));
    }

    fn visit_ts_type_parameter_instantiation(&mut self, node: TsTypeParameterInstantiation) {
        if let AngleContext::CallArguments { canonical } = self.context {
            self.found |= signature_type_arguments(
                self.formatter,
                node,
                SignatureParameters::Value,
                canonical,
            ) == TypeParameterLookahead::ClosingAngle;
        } else {
            self.found = true;
        }
    }
    fn visit_arrow_function_expression(&mut self, node: ArrowFunctionExpression) {
        if matches!(self.context, AngleContext::CallArguments { .. }) {
            if let Some(parameters) = node.type_parameters(self.formatter.ast) {
                self.visit_ts_type_parameter_declaration(parameters);
            }
        } else {
            node.visit_children_with(self);
        }
    }
    fn visit_call_expression(&mut self, node: CallExpression) {
        if self.context == AngleContext::Operand {
            node.visit_children_with(self);
            return;
        }
        let ast = self.formatter.ast;
        let callee = node.callee(ast);
        if !matches!(ast.expr_data(callee), ExprData::IdentifierReference(_)) {
            self.visit_expr(callee);
        }
        // An optional link blocks what follows it. Its callee may already
        // have supplied a closer, as in `make<T>()?.()`.
        if node.optional(ast) || ends_call_parameter_prefix(ast, callee) {
            return;
        }
        if let Some(arguments) = node.type_arguments(ast) {
            self.visit_ts_type_parameter_instantiation(arguments);
        } else {
            self.visit_call_arguments(node);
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
