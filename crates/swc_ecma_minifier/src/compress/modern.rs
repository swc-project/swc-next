//! Restores optional chains, nullish coalescing, and logical assignments.
//!
//! ```js
//! // Before
//! x === null || x === void 0 ? void 0 : x.m();
//! x !== null && x !== void 0 ? x : fallback();
//! x || (x = init());
//!
//! // After (ES2021)
//! x?.m();
//! x ?? fallback();
//! x ||= init();
//! ```

use swc_next_ecma_ast::{
    AssignmentExpression, AssignmentOperator, Ast, BinaryOperator, ConditionalExpression, Expr,
    ExprData, GetSpan, LogicalExpression, LogicalOperator, MemberExpression, NodeId,
    PropertyKeyData, ReturnStatement, SetSpan, SimpleAssignmentTargetData, Span, Stmt, StmtData,
    SymbolId,
};

use super::{
    Candidates, Compressor, Constant,
    reduce::StatementListInfo,
    value::{Value, skip_parentheses},
};

/// The operands kept from a downleveled conditional or nullish return guard.
/// Plan before reduction so eliminated reads do not keep temporary bindings alive.
pub(super) enum NullishRewrite {
    Coalesce {
        base: Expr,
        fallback: Option<Expr>,
    },
    Chain {
        base: Expr,
        head: Expr,
        body: Expr,
        detached: bool,
    },
}

impl NullishRewrite {
    pub(super) fn plan(
        ast: &Ast<'_>,
        candidates: &Candidates,
        conditional: ConditionalExpression,
        removable_temp: impl Fn(SymbolId) -> bool,
        removed: &mut Vec<NodeId>,
    ) -> Option<Self> {
        Self::plan_parts(
            ast,
            candidates,
            conditional.test(ast),
            Some(conditional.consequent(ast)),
            Some(conditional.alternate(ast)),
            removable_temp,
            removed,
        )
    }

    pub(super) fn plan_parts(
        ast: &Ast<'_>,
        candidates: &Candidates,
        test: Expr,
        consequent: Option<Expr>,
        alternate: Option<Expr>,
        removable_temp: impl Fn(SymbolId) -> bool,
        removed: &mut Vec<NodeId>,
    ) -> Option<Self> {
        let test = skip_parentheses(ast, test).as_logical_expression(ast)?;
        let (op, present, absent) = match test.operator(ast) {
            LogicalOperator::Or => (BinaryOperator::StrictEqual, alternate, consequent),
            LogicalOperator::And => (BinaryOperator::StrictNotEqual, consequent, alternate),
            _ => return None,
        };
        let present = present?;
        // Loose equality also matches document.all.
        let (base, first_null) = strict_test(ast, candidates, test.left(ast), op)?;
        let (second, second_null) = strict_test(ast, candidates, test.right(ast), op)?;
        let binding = match base.as_assignment_expression(ast) {
            Some(assign) if assign.operator(ast) == AssignmentOperator::Assign => {
                Expr::IdentifierReference(
                    assign
                        .left(ast)
                        .as_simple_assignment_target(ast)?
                        .as_identifier_reference(ast)?,
                )
            }
            _ => base,
        };
        let symbol = candidates.stable_bindings.get(&binding.node_id())?;
        let same = |expr| {
            candidates
                .stable_bindings
                .get(&skip_parentheses(ast, expr).node_id())
                == Some(symbol)
        };
        if first_null == second_null || !same(second) {
            return None;
        }
        // A transpiler temporary with only this write and the two reads
        // below can disappear. Keep assignments that name their RHS.
        let value = if let Some(assign) = base.as_assignment_expression(ast)
            && removable_temp(*symbol)
            && !crate::mangle::takes_name(ast, assign.right(ast), true, true)
        {
            assign.right(ast)
        } else {
            base
        };
        let (rewrite, repeated) = if same(present) {
            (
                Self::Coalesce {
                    base: value,
                    fallback: absent,
                },
                present,
            )
        } else {
            if absent.is_some_and(|expr| {
                !matches!(constant(ast, candidates, expr), Some(Value::Undefined))
            }) {
                return None;
            }
            let body = skip_parentheses(ast, present);
            let mut head = body;
            loop {
                let object = match ast.expr_data(head) {
                    ExprData::MemberExpression(m) => m.object(ast),
                    ExprData::CallExpression(c) => c.callee(ast),
                    _ => return None,
                };
                if same(object) {
                    break (
                        Self::Chain {
                            base: value,
                            head,
                            body,
                            detached: head.is_call_expression(ast) && value != base,
                        },
                        object,
                    );
                }
                head = object;
            }
        };
        if value != base {
            removed.push(binding.node_id());
        }
        removed.extend([second.node_id(), skip_parentheses(ast, repeated).node_id()]);
        Some(rewrite)
    }

    pub(super) fn apply(self, ast: &mut Ast<'_>, span: Span) -> Expr {
        match self {
            Self::Coalesce { base, fallback } => {
                let fallback = fallback.unwrap_or_else(|| super::undefined(ast, span));
                ast.expr_logical_expression(
                    span,
                    base,
                    fallback,
                    LogicalOperator::NullishCoalescing,
                )
            }
            Self::Chain {
                base,
                head,
                body,
                detached,
            } => {
                match ast.expr_data(head) {
                    ExprData::MemberExpression(member) => {
                        member.set_object(ast, base);
                        member.set_optional(ast, true);
                    }
                    ExprData::CallExpression(call) => {
                        // A function read into a temporary is called without a receiver.
                        let callee = if detached {
                            let zero = super::number(ast, span, 0.0);
                            super::statements::sequence(ast, &[zero, base])
                        } else {
                            base
                        };
                        call.set_callee(ast, callee);
                        call.set_optional(ast, true);
                    }
                    _ => unreachable!(),
                }
                ast.expr_chain_expression(span, body)
            }
        }
    }
}

/// Plans nullish rewrites from strict nullish `if (...) return ...;` guards in
/// collected statement lists before `Reduction::build`.
pub(super) fn plan_return_guards(
    ast: &Ast<'_>,
    candidates: &mut Candidates,
    statement_lists: &[StatementListInfo],
    removable_temp: impl Fn(SymbolId) -> bool,
    removed_code: &mut Vec<NodeId>,
    removed_returns: &mut Vec<NodeId>,
) {
    for info in statement_lists {
        let mut iter = info.list.iter().peekable();
        while let Some(id) = iter.next() {
            let stmt = ast.get_node_in_sub_range(id);
            let StmtData::IfStatement(branch) = ast.stmt_data(stmt) else {
                continue;
            };
            let Some(cons_ret) = single_return(ast, branch.consequent(ast)) else {
                continue;
            };
            let cons_arg = cons_ret.argument(ast);
            if let Some(alt_stmt) = branch.alternate(ast) {
                let Some(alt_ret) = single_return(ast, alt_stmt) else {
                    continue;
                };
                let alt_arg = alt_ret.argument(ast);
                // See `Compressor::async_generator`.
                if info.async_generator && (cons_arg.is_none() || alt_arg.is_none()) {
                    continue;
                }
                if let Some(rewrite) = NullishRewrite::plan_parts(
                    ast,
                    candidates,
                    branch.test(ast),
                    cons_arg,
                    alt_arg,
                    &removable_temp,
                    removed_code,
                ) {
                    candidates.nullish_rewrites.insert(stmt.node_id(), rewrite);
                }
                continue;
            }
            if let Some(&next_id) = iter.peek() {
                let next_stmt = ast.get_node_in_sub_range(next_id);
                let StmtData::ReturnStatement(next_ret) = ast.stmt_data(next_stmt) else {
                    continue;
                };
                let alt_arg = next_ret.argument(ast);
                // See `Compressor::async_generator`.
                if info.async_generator && (cons_arg.is_none() || alt_arg.is_none()) {
                    continue;
                }
                if let Some(rewrite) = NullishRewrite::plan_parts(
                    ast,
                    candidates,
                    branch.test(ast),
                    cons_arg,
                    alt_arg,
                    &removable_temp,
                    removed_code,
                ) {
                    candidates.nullish_rewrites.insert(stmt.node_id(), rewrite);
                    removed_returns.push(next_stmt.node_id());
                    iter.next();
                }
            } else if info.function_body
                && !info.async_generator
                && cons_arg.is_some()
                && let Some(rewrite) = NullishRewrite::plan_parts(
                    ast,
                    candidates,
                    branch.test(ast),
                    cons_arg,
                    None,
                    &removable_temp,
                    removed_code,
                )
            {
                candidates.nullish_rewrites.insert(stmt.node_id(), rewrite);
            }
        }
    }
}

fn single_return(ast: &Ast<'_>, mut stmt: Stmt) -> Option<ReturnStatement> {
    loop {
        match ast.stmt_data(stmt) {
            StmtData::ReturnStatement(ret) => return Some(ret),
            StmtData::BlockStatement(block) => {
                let body = block.body(ast);
                if body.len() != 1 {
                    return None;
                }
                stmt = body.get_node(ast, 0)?;
            }
            _ => return None,
        }
    }
}

/// Returns the checked operand and whether it was compared to null.
fn strict_test(
    ast: &Ast<'_>,
    candidates: &Candidates,
    expr: Expr,
    op: BinaryOperator,
) -> Option<(Expr, bool)> {
    let binary = skip_parentheses(ast, expr).as_binary_expression(ast)?;
    if binary.operator(ast) != op {
        return None;
    }
    let left = skip_parentheses(ast, binary.left(ast));
    let right = skip_parentheses(ast, binary.right(ast));
    for (literal, checked) in [(right, left), (left, right)] {
        match constant(ast, candidates, literal) {
            Some(Value::Null) => return Some((checked, true)),
            Some(Value::Undefined) => return Some((checked, false)),
            _ => {}
        }
    }
    None
}

fn constant<'a>(ast: &Ast<'a>, candidates: &Candidates, expr: Expr) -> Option<Value<'a>> {
    let expr = skip_parentheses(ast, expr);
    match candidates.globals.get(&expr.node_id()) {
        Some(Constant::Undefined) => Some(Value::Undefined),
        Some(Constant::Null) => Some(Value::Null),
        _ => Value::of(ast, expr),
    }
}

#[derive(PartialEq)]
enum StaticKey<'a> {
    String(&'a [u8]),
    Number(f64),
}

fn static_property_key<'a>(ast: &'a Ast<'a>, member: MemberExpression) -> Option<StaticKey<'a>> {
    match ast.property_key_data(member.property(ast)) {
        PropertyKeyData::IdentifierName(name) if !member.computed(ast) => {
            Some(StaticKey::String(ast.get_utf8(name.name(ast)).as_bytes()))
        }
        PropertyKeyData::Expr(expr) if member.computed(ast) => {
            match ast.expr_data(skip_parentheses(ast, expr)) {
                ExprData::StringLiteral(literal) => Some(StaticKey::String(
                    ast.get_wtf8(literal.value(ast)).as_bytes(),
                )),
                ExprData::NumericLiteral(literal) => {
                    let value = literal.value(ast);
                    if value.is_nan() {
                        return None;
                    }
                    Some(StaticKey::Number(if value == 0.0 { 0.0 } else { value }))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

impl Compressor {
    pub(super) fn shorten_guard(&self, ast: &mut Ast<'_>, expr: Expr) -> Expr {
        expr.as_logical_expression(ast)
            .and_then(|logical| self.logical_assignment(ast, logical))
            .unwrap_or(expr)
    }

    pub(super) fn logical_assignment(
        &self,
        ast: &mut Ast<'_>,
        logical: LogicalExpression,
    ) -> Option<Expr> {
        if !self.options.conditionals || self.options.target < 2021 {
            return None;
        }
        let assign = skip_parentheses(ast, logical.right(ast)).as_assignment_expression(ast)?;
        if assign.operator(ast) != AssignmentOperator::Assign {
            return None;
        }
        let left = skip_parentheses(ast, logical.left(ast));
        let target = assign.left(ast).as_simple_assignment_target(ast)?;
        let removed_read = match ast.simple_assignment_target_data(target) {
            SimpleAssignmentTargetData::IdentifierReference(target) => {
                let bindings = &self.candidates.stable_bindings;
                let symbol = bindings.get(&target.node_id())?;
                if bindings.get(&left.node_id()) != Some(symbol) {
                    return None;
                }
                None
            }
            SimpleAssignmentTargetData::MemberExpression(right_member) => {
                let left_member = left.as_member_expression(ast)?;
                if left_member.optional(ast) || right_member.optional(ast) {
                    return None;
                }
                if static_property_key(ast, left_member)? != static_property_key(ast, right_member)?
                {
                    return None;
                }
                let left_obj = skip_parentheses(ast, left_member.object(ast));
                let right_obj = skip_parentheses(ast, right_member.object(ast));
                match (ast.expr_data(left_obj), ast.expr_data(right_obj)) {
                    (ExprData::ThisExpression(_), ExprData::ThisExpression(_)) => None,
                    (ExprData::IdentifierReference(_), ExprData::IdentifierReference(_)) => {
                        let bindings = &self.candidates.stable_bindings;
                        let symbol = bindings.get(&right_obj.node_id())?;
                        if bindings.get(&left_obj.node_id()) != Some(symbol)
                            || !self.candidates.immutable_bindings.contains(*symbol)
                        {
                            return None;
                        }
                        // Keep the earlier read (`left_obj`) and drop `right_obj` so
                        // `collapse_vars` pairs match `removed_reads`.
                        right_member.set_object(ast, left_obj);
                        Some(right_obj.node_id())
                    }
                    _ => return None,
                }
            }
            _ => return None,
        };
        let op = match logical.operator(ast) {
            LogicalOperator::And => AssignmentOperator::LogicalAndAssign,
            LogicalOperator::Or => AssignmentOperator::LogicalOrAssign,
            LogicalOperator::NullishCoalescing => AssignmentOperator::NullishAssign,
        };
        assign.set_operator(ast, op);
        assign.set_span(ast, logical.span(ast));
        if let Some(read) = removed_read {
            self.removed_reads.borrow_mut().push(read);
        }
        Some(Expr::AssignmentExpression(assign))
    }

    /// Shortens self-assignments to compound or logical assignment operators:
    /// - `x = x + y` -> `x += y` and `o.p = o.p + y` -> `o.p += y` (`evaluate`)
    /// - `x = x || y` -> `x ||= y` for mutable local bindings (`conditionals`, ES2021+)
    pub(super) fn compress_self_assignment(
        &self,
        ast: &mut Ast<'_>,
        assignment: AssignmentExpression,
    ) {
        if assignment.operator(ast) != AssignmentOperator::Assign {
            return;
        }
        let Some(target) = assignment.left(ast).as_simple_assignment_target(ast) else {
            return;
        };
        let right = skip_parentheses(ast, assignment.right(ast));
        match ast.expr_data(right) {
            ExprData::BinaryExpression(binary) if self.options.evaluate => {
                let Some(op) = compound_operator(binary.operator(ast), self.options.target) else {
                    return;
                };
                let rhs_left = skip_parentheses(ast, binary.left(ast));
                let removed_read = match ast.simple_assignment_target_data(target) {
                    SimpleAssignmentTargetData::IdentifierReference(lhs) => {
                        let bindings = &self.candidates.stable_bindings;
                        let Some(symbol) = bindings.get(&lhs.node_id()) else {
                            return;
                        };
                        if bindings.get(&rhs_left.node_id()) != Some(symbol) {
                            return;
                        }
                        Some(rhs_left.node_id())
                    }
                    SimpleAssignmentTargetData::MemberExpression(lhs_member) => {
                        let Some(rhs_member) = rhs_left.as_member_expression(ast) else {
                            return;
                        };
                        if lhs_member.optional(ast)
                            || rhs_member.optional(ast)
                            || static_property_key(ast, lhs_member).is_none()
                            || static_property_key(ast, lhs_member)
                                != static_property_key(ast, rhs_member)
                        {
                            return;
                        }
                        let lhs_obj = skip_parentheses(ast, lhs_member.object(ast));
                        let rhs_obj = skip_parentheses(ast, rhs_member.object(ast));
                        match (ast.expr_data(lhs_obj), ast.expr_data(rhs_obj)) {
                            (ExprData::ThisExpression(_), ExprData::ThisExpression(_)) => None,
                            (
                                ExprData::IdentifierReference(_),
                                ExprData::IdentifierReference(_),
                            ) => {
                                let bindings = &self.candidates.stable_bindings;
                                let Some(symbol) = bindings.get(&lhs_obj.node_id()) else {
                                    return;
                                };
                                if bindings.get(&rhs_obj.node_id()) != Some(symbol) {
                                    return;
                                }
                                Some(rhs_obj.node_id())
                            }
                            _ => return,
                        }
                    }
                    _ => return,
                };
                assignment.set_operator(ast, op);
                assignment.set_right(ast, binary.right(ast));
                if let Some(read) = removed_read {
                    self.removed_reads.borrow_mut().push(read);
                }
            }
            ExprData::LogicalExpression(logical)
                if self.options.conditionals && self.options.target >= 2021 =>
            {
                let SimpleAssignmentTargetData::IdentifierReference(lhs) =
                    ast.simple_assignment_target_data(target)
                else {
                    return;
                };
                let bindings = &self.candidates.stable_bindings;
                let Some(&symbol) = bindings.get(&lhs.node_id()) else {
                    return;
                };
                if !self.candidates.mutable_bindings.contains(symbol) {
                    return;
                }
                let rhs_left = skip_parentheses(ast, logical.left(ast));
                if bindings.get(&rhs_left.node_id()) != Some(&symbol) {
                    return;
                }
                let rhs_right = logical.right(ast);
                if (self.options.keep_fn_names || self.options.keep_class_names)
                    && crate::mangle::takes_name(
                        ast,
                        rhs_right,
                        self.options.keep_fn_names,
                        self.options.keep_class_names,
                    )
                {
                    return;
                }
                let op = match logical.operator(ast) {
                    LogicalOperator::And => AssignmentOperator::LogicalAndAssign,
                    LogicalOperator::Or => AssignmentOperator::LogicalOrAssign,
                    LogicalOperator::NullishCoalescing => AssignmentOperator::NullishAssign,
                };
                assignment.set_operator(ast, op);
                assignment.set_right(ast, rhs_right);
                self.removed_reads.borrow_mut().push(rhs_left.node_id());
            }
            _ => {}
        }
    }
}

fn compound_operator(op: BinaryOperator, target: u16) -> Option<AssignmentOperator> {
    Some(match op {
        BinaryOperator::Add => AssignmentOperator::AddAssign,
        BinaryOperator::Subtract => AssignmentOperator::SubtractAssign,
        BinaryOperator::Multiply => AssignmentOperator::MultiplyAssign,
        BinaryOperator::Divide => AssignmentOperator::DivideAssign,
        BinaryOperator::Modulo => AssignmentOperator::ModuloAssign,
        BinaryOperator::BitwiseAnd => AssignmentOperator::BitwiseAndAssign,
        BinaryOperator::BitwiseOr => AssignmentOperator::BitwiseOrAssign,
        BinaryOperator::BitwiseXor => AssignmentOperator::BitwiseXorAssign,
        BinaryOperator::LeftShift => AssignmentOperator::LeftShiftAssign,
        BinaryOperator::RightShift => AssignmentOperator::RightShiftAssign,
        BinaryOperator::UnsignedRightShift => AssignmentOperator::UnsignedRightShiftAssign,
        BinaryOperator::Exponent if target >= 2016 => AssignmentOperator::ExponentAssign,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;
    use swc_next_ecma_ast::SourceType;
    use swc_next_ecma_codegen::{Options as GeneratorOptions, generate};
    use swc_next_ecma_parser::{NoTokenParserConfig, Options as ParseOptions, Parser};

    use crate::{CompressOptions, Minifier, MinifierOptions};

    fn minify_once(source: &str, target: u16, source_type: SourceType) -> String {
        let allocator = Allocator::new();
        let parse_options = ParseOptions {
            source_type,
            preserve_parens: false,
            ..ParseOptions::default()
        };
        let parsed = Parser::init(&allocator, source, parse_options, NoTokenParserConfig).parse();
        assert!(parsed.diagnostics.is_empty());
        let mut ast = parsed.ast;
        let options = MinifierOptions {
            compress: Some(CompressOptions {
                target,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        Minifier::minify(&mut ast, options);
        generate(
            &ast,
            GeneratorOptions {
                minify: true,
                comments: false,
                ..GeneratorOptions::default()
            },
        )
        .code
    }

    fn minify(source: &str, target: u16) -> String {
        let output = minify_once(source, target, SourceType::Script);
        assert_eq!(minify_once(&output, target, SourceType::Script), output);
        output
    }

    fn minify_module(source: &str, target: u16) -> String {
        let output = minify_once(source, target, SourceType::Module);
        assert_eq!(minify_once(&output, target, SourceType::Module), output);
        output
    }

    #[test]
    fn nullish_return_guards() {
        for target in [2020, 2021] {
            let output = minify(
                "function f(x){if(x===null||x===void 0)return;return x.run()}",
                target,
            );
            assert_eq!(output, "function f(x){return x?.run()}");
        }

        let output = minify(
            "function f(x){if(x===null||x===void 0)return;return x.run()}",
            2019,
        );
        assert_eq!(output, "function f(x){if(x!=null)return x.run()}");

        let output = minify(
            "function f(x){if(x===null||x===void 0){return}return x.run()}",
            2020,
        );
        assert_eq!(output, "function f(x){return x?.run()}");

        let output = minify(
            "function f(x){if(x===null||x===void 0)return;else return x.run()}",
            2020,
        );
        assert_eq!(output, "function f(x){return x?.run()}");

        let output = minify(
            "function f(x){if(x!==null&&x!==void 0)return x.run();return}",
            2020,
        );
        assert_eq!(output, "function f(x){return x?.run()}");

        let output = minify(
            "function f(x){if(x!==null&&x!==void 0)return x.run()}",
            2020,
        );
        assert_eq!(output, "function f(x){return x?.run()}");

        let output = minify(
            "function f(c,x){if(c){if(x!==null&&x!==void 0)return x.run()}return 1}",
            2020,
        );
        assert_eq!(output, "function f(c,x){return c&&x!=null?x.run():1}");

        let output = minify(
            "function f(x){if(x===null||x===void 0)return fallback();return x}",
            2020,
        );
        assert_eq!(output, "function f(x){return x??fallback()}");

        let output = minify(
            "function f(x){if(x!==null&&x!==void 0)return x;return fallback()}",
            2020,
        );
        assert_eq!(output, "function f(x){return x??fallback()}");

        let output = minify("function f(x){if(x==null)return;return x.run()}", 2021);
        assert_eq!(output, "function f(x){if(x!=null)return x.run()}");

        let output = minify(
            "async function*f(x){if(x===null||x===void 0)return;return x.run()}",
            2021,
        );
        assert_eq!(output, "async function*f(x){if(x!=null)return x.run()}");

        let output = minify(
            "async function*f(x){if(x!==null&&x!==void 0)return x.run()}",
            2021,
        );
        assert_eq!(output, "async function*f(x){if(x!=null)return x.run()}");

        let output = minify(
            "async function*f(x){return()=>{if(x===null||x===void 0)return;return x.run()}}",
            2020,
        );
        assert_eq!(output, "async function*f(x){return()=>x?.run()}");

        let output = minify(
            "async function f(x){if(x===null||x===void 0)return;return x.run()}",
            2020,
        );
        assert_eq!(output, "async function f(x){return x?.run()}");

        let output = minify(
            "function f(){const x=get();if(x===null||x===void 0)return;return x.run()}",
            2020,
        );
        assert_eq!(output, "function f(){return get()?.run()}");

        let output = minify(
            "function f(){var t;if((t=get())===null||t===void 0)return;return t.run()}",
            2020,
        );
        assert_eq!(output, "function f(){return get()?.run()}");

        let output = minify(
            "function f(){const x=null,y=g();if(x===null||x===void 0)return;return x.run(y)}",
            2020,
        );
        assert_eq!(output, "function f(){let y=g();return null?.run(y)}");
    }

    #[test]
    fn property_logical_assignments() {
        let output = minify(
            "function f(obj){return obj.ready||(obj.ready=init())}",
            2021,
        );
        assert_eq!(output, "function f(obj){return obj.ready||=init()}");

        let output = minify(
            "function f(obj){return obj.ready&&(obj.ready=init())}",
            2021,
        );
        assert_eq!(output, "function f(obj){return obj.ready&&=init()}");

        let output = minify(
            "function f(obj){return obj.ready??(obj.ready=init())}",
            2021,
        );
        assert_eq!(output, "function f(obj){return obj.ready??=init()}");

        let output = minify("function f(){return this.ready||(this.ready=init())}", 2021);
        assert_eq!(output, "function f(){return this.ready||=init()}");

        let output = minify("function f(obj){if(!obj.ready)obj.ready=init()}", 2021);
        assert_eq!(output, "function f(obj){obj.ready||=init()}");

        let output = minify("function f(obj){if(obj.ready)obj.ready=init()}", 2021);
        assert_eq!(output, "function f(obj){obj.ready&&=init()}");

        let output = minify(
            "function f(obj){return obj[\"foo-bar\"]||(obj[\"foo-bar\"]=init())}",
            2021,
        );
        assert_eq!(output, "function f(obj){return obj[\"foo-bar\"]||=init()}");

        let output = minify("function f(obj){return obj[0]||(obj[0]=init())}", 2021);
        assert_eq!(output, "function f(obj){return obj[0]||=init()}");

        let output = minify(
            "function f(){const obj=get();return obj.ready||(obj.ready=init())}",
            2021,
        );
        assert_eq!(output, "function f(){return get().ready||=init()}");

        let output = minify(
            "function f(obj){return obj.ready||(obj.ready=init())}",
            2020,
        );
        assert_eq!(
            output,
            "function f(obj){return obj.ready||(obj.ready=init())}"
        );

        let output = minify(
            "function f(obj){return obj.ready||(obj.ready=(obj=other,init()))}",
            2021,
        );
        assert_eq!(
            output,
            "function f(obj){return obj.ready||(obj.ready=(obj=other,init()))}"
        );

        let output = minify("function f(){return g.ready||(g.ready=init())}", 2021);
        assert_eq!(output, "function f(){return g.ready||(g.ready=init())}");

        let output = minify("function f(a){return a.b.ready||(a.b.ready=init())}", 2021);
        assert_eq!(
            output,
            "function f(a){return a.b.ready||(a.b.ready=init())}"
        );

        let output = minify("function f(obj,k){return obj[k]||(obj[k]=init())}", 2021);
        assert_eq!(output, "function f(obj,k){return obj[k]||(obj[k]=init())}");

        let output = minify(
            "function f(obj){return obj.ready||(obj.ready=(arguments[0]=other,init()))}",
            2021,
        );
        assert_eq!(
            output,
            "function f(obj){return obj.ready||(obj.ready=(arguments[0]=other,init()))}"
        );

        let output = minify_module(
            "import{obj}from\"m\";export function f(){return obj.ready||(obj.ready=init())}",
            2021,
        );
        assert_eq!(
            output,
            "import{obj}from\"m\";export function f(){return obj.ready||(obj.ready=init())}"
        );

        let output = minify(
            "function f(items){for(var obj of items)use(()=>obj.ready||(obj.ready=init()))}",
            2021,
        );
        assert_eq!(
            output,
            "function f(items){for(var obj of items)use(()=>obj.ready||(obj.ready=init()))}"
        );
    }

    #[test]
    fn self_assignments() {
        let output = minify("function f(x,y){x=x+y;x=x-y;x=x*y;x=x|y;return x}", 2019);
        assert_eq!(output, "function f(x,y){return x+=y,x-=y,x*=y,x|=y}");

        let output = minify("function f(x,y){x=x**y;return x}", 2016);
        assert_eq!(output, "function f(x,y){return x**=y}");

        let output = minify("function f(x,y){x=x**y;return x}", 2015);
        assert_eq!(output, "function f(x,y){return x=x**y}");

        let output = minify("function f(o,y){o.count=o.count+y;this.n=this.n*2}", 2019);
        assert_eq!(output, "function f(o,y){o.count+=y,this.n*=2}");

        let output = minify("function f(y){const o=get();o.count=o.count+y}", 2019);
        assert_eq!(output, "function f(y){get().count+=y}");

        let output = minify("function f(y){g=g+y;g.count=g.count+y}", 2019);
        assert_eq!(output, "function f(y){g=g+y,g.count=g.count+y}");

        let output = minify("function f(x,y){x=x||y;x=x&&y;x=x??y;return x}", 2021);
        assert_eq!(output, "function f(x,y){return x||=y,x&&=y,x??=y}");

        let output = minify("function f(x,y){x=x||y;return x}", 2020);
        assert_eq!(output, "function f(x,y){return x=x||y}");

        let output = minify("function f(o,y){o.p=o.p||y}", 2021);
        assert_eq!(output, "function f(o,y){o.p=o.p||y}");

        let output = minify("function f(y){const x=1;x=x||y;return x}", 2021);
        assert_eq!(output, "function f(y){const x=1;return x=x||y,x}");

        let output = minify("function f(y){return function g(){g=g||y}}", 2021);
        assert_eq!(output, "function f(y){return function g(){g=g||y}}");
    }
}
