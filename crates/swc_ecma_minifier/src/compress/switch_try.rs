//! Simplifies `switch` statements and empty `try`/`catch`/`finally` blocks
//! (`dead_code`, `conditionals`, `blocks`).
//!
//! ```js
//! // Before
//! switch (1) { case 1: a(); break; case 2: b(); break; }
//! try { work(); } finally {}
//!
//! // After
//! a();
//! work();
//! ```

use swc_next_ecma_ast::{
    Ast, BinaryOperator, Expr, ExprData, GetSpan, LogicalOperator, NodeKindData, Span, Stmt,
    SubRange,
};

use super::{
    Compressor, conditionals, dead_code,
    effects::may_have_side_effects,
    equiv,
    fold::values_strict_eq,
    statements, tails,
    value::{Value, skip_parentheses},
};

impl Compressor {
    /// Simplifies empty, constant-discriminant, single-clause, and two-clause
    /// `switch` statements after trailing empty cases and trailing breaks have
    /// been trimmed.
    pub(super) fn simplify_switch(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        statement: swc_next_ecma_ast::SwitchStatement,
    ) -> Option<Stmt> {
        let cases = statement.cases(ast);
        let span = node.span(ast);
        if self.options.dead_code
            && !cases.is_empty()
            && let Some(folded) = self.simplify_constant_switch(ast, span, statement, cases)
        {
            return Some(folded);
        }
        match cases.len() {
            0 if self.options.dead_code => {
                let disc = statement.discriminant(ast);
                let stmt = ast.stmt_expression_statement(span, disc);
                if self.options.side_effects || self.options.negate_iife {
                    Some(self.drop_statement_values(ast, stmt).unwrap_or(stmt))
                } else {
                    Some(stmt)
                }
            }
            1 if self.options.dead_code || self.options.conditionals => {
                let case = ast.get_node_in_sub_range(cases.iter().next()?);
                let consequent = case.consequent(ast);
                if tails::has_unlabeled_switch_break(ast, consequent) {
                    return None;
                }
                let disc = statement.discriminant(ast);
                let has_lexical = consequent
                    .iter()
                    .any(|id| dead_code::is_lexical(ast, ast.get_node_in_sub_range(id)));
                match case.test(ast) {
                    None if self.options.dead_code => {
                        let disc_stmt = ast.stmt_expression_statement(disc.span(ast), disc);
                        let disc_stmt = if self.options.side_effects || self.options.negate_iife {
                            let stripped = self
                                .drop_statement_values(ast, disc_stmt)
                                .unwrap_or(disc_stmt);
                            if matches!(
                                ast.kind_data(stripped.node_id()),
                                NodeKindData::EmptyStatement(_)
                            ) {
                                equiv::record_removed_expr_reads(
                                    ast,
                                    disc,
                                    &self.candidates.local_references,
                                    &mut self.removed_reads.borrow_mut(),
                                );
                                None
                            } else {
                                Some(stripped)
                            }
                        } else {
                            Some(disc_stmt)
                        };
                        if let Some(disc_stmt) = disc_stmt
                            && has_lexical
                        {
                            let inner = ast.block_statement(span, consequent);
                            if self.options.blocks {
                                self.compress_held_block(ast, inner);
                            }
                            let body = ast.add_sub_range([disc_stmt, Stmt::BlockStatement(inner)]);
                            let block = ast.block_statement(span, body);
                            return Some(Stmt::BlockStatement(block));
                        }
                        let mut stmts = Vec::with_capacity(consequent.len() + 1);
                        if let Some(disc_stmt) = disc_stmt {
                            stmts.push(disc_stmt);
                        }
                        stmts.extend(consequent.iter().map(|id| ast.get_node_in_sub_range(id)));
                        let body = ast.add_sub_range(stmts);
                        let block = ast.block_statement(span, body);
                        if self.options.blocks {
                            self.compress_held_block(ast, block);
                        }
                        Some(Stmt::BlockStatement(block))
                    }
                    Some(test) if self.options.conditionals => {
                        if has_lexical {
                            return None;
                        }
                        if consequent.is_empty() {
                            // `switch (x) { case sideEffect(): }` only evaluates `x` then `sideEffect()`.
                            let exprs = ast.add_sub_range([disc, test]);
                            let seq = ast.expr_sequence_expression(span, exprs);
                            let stmt = ast.stmt_expression_statement(span, seq);
                            return Some(
                                if self.options.side_effects || self.options.negate_iife {
                                    self.drop_statement_values(ast, stmt).unwrap_or(stmt)
                                } else {
                                    stmt
                                },
                            );
                        }
                        let cmp_bin =
                            ast.binary_expression(span, disc, test, BinaryOperator::StrictEqual);
                        self.compress_binary(ast, cmp_bin);
                        let mut cmp_expr = Expr::BinaryExpression(cmp_bin);
                        if self.options.evaluate
                            && let Some(folded) = self.fold_binary(ast, cmp_expr, cmp_bin)
                        {
                            cmp_expr = folded;
                        }
                        if self.options.dead_code
                            && let Some(known) =
                                Value::of(ast, cmp_expr).and_then(Value::to_boolean)
                        {
                            if known {
                                let block = ast.block_statement(span, consequent);
                                if self.options.blocks {
                                    self.compress_held_block(ast, block);
                                }
                                return Some(Stmt::BlockStatement(block));
                            } else if !tails::has_hoisted_decls(ast, consequent) {
                                let body_stmts: Vec<_> = consequent
                                    .iter()
                                    .map(|id| ast.get_node_in_sub_range(id))
                                    .collect();
                                equiv::record_removed_stmt_reads(
                                    ast,
                                    &body_stmts,
                                    &self.candidates.local_references,
                                    &mut self.removed_reads.borrow_mut(),
                                );
                                return Some(ast.stmt_empty_statement(span));
                            }
                        }
                        let block = ast.block_statement(span, consequent);
                        if self.options.blocks {
                            self.compress_held_block(ast, block);
                        }
                        let if_stmt =
                            ast.if_statement(span, cmp_expr, Stmt::BlockStatement(block), None);
                        if self.options.blocks {
                            statements::unwrap_if(ast, if_stmt);
                        }
                        let if_node = Stmt::IfStatement(if_stmt);
                        if let Some(replacement) = self.compress_if(ast, if_node) {
                            let replacement =
                                if self.options.side_effects || self.options.negate_iife {
                                    self.drop_statement_values(ast, replacement)
                                        .unwrap_or(replacement)
                                } else {
                                    replacement
                                };
                            return Some(replacement);
                        }
                        Some(if_node)
                    }
                    _ => None,
                }
            }
            2 if self.options.conditionals => self.simplify_two_case_switch(ast, span, statement),
            _ => None,
        }
    }

    /// Evaluates a `switch` statement whose discriminant and preceding `case`
    /// tests are primitive constants, replacing it with the matched statements
    /// when no inner `break;` or skipped declaration blocks elimination.
    fn simplify_constant_switch(
        &mut self,
        ast: &mut Ast<'_>,
        span: Span,
        statement: swc_next_ecma_ast::SwitchStatement,
        cases: SubRange<swc_next_ecma_ast::SwitchCase>,
    ) -> Option<Stmt> {
        let disc = statement.discriminant(ast);
        let disc_val = Value::of(ast, disc)?;
        if disc_val == Value::BigInt {
            return None;
        }
        let case_list: Vec<_> = cases
            .iter()
            .map(|id| ast.get_node_in_sub_range(id))
            .collect();
        let mut matched: Option<usize> = None;
        let mut default_idx: Option<usize> = None;
        for (idx, &case) in case_list.iter().enumerate() {
            match case.test(ast) {
                None => default_idx = Some(idx),
                Some(test) => {
                    let test_val = Value::of(ast, test)?;
                    if values_strict_eq(disc_val, test_val)? {
                        matched = Some(idx);
                        break;
                    }
                }
            }
        }
        let entry = matched.or(default_idx);
        let (executed_range, mut kept_stmts) = match entry {
            None => (case_list.len()..case_list.len(), Vec::new()),
            Some(start) => {
                let mut end = start;
                let mut stmts = Vec::new();
                for (idx, &case) in case_list.iter().enumerate().skip(start) {
                    end = idx + 1;
                    let consequent = case.consequent(ast);
                    stmts.extend(consequent.iter().map(|id| ast.get_node_in_sub_range(id)));
                    if let Some(&last) = stmts.last()
                        && statements::always_jumps(ast, last)
                    {
                        if tails::is_unlabeled_break(ast, last) {
                            stmts.pop();
                        }
                        break;
                    }
                }
                (start..end, stmts)
            }
        };
        if kept_stmts.iter().any(|&s| {
            let list = ast.add_sub_range([s]);
            tails::has_unlabeled_switch_break(ast, list)
        }) {
            return None;
        }
        for (idx, &case) in case_list.iter().enumerate() {
            if executed_range.contains(&idx) {
                continue;
            }
            let consequent = case.consequent(ast);
            if tails::has_hoisted_decls(ast, consequent)
                || consequent
                    .iter()
                    .any(|id| dead_code::is_lexical(ast, ast.get_node_in_sub_range(id)))
            {
                return None;
            }
        }
        {
            let mut removed = self.removed_reads.borrow_mut();
            for (idx, &case) in case_list.iter().enumerate() {
                if let Some(test) = case.test(ast) {
                    equiv::record_removed_expr_reads(
                        ast,
                        test,
                        &self.candidates.local_references,
                        &mut removed,
                    );
                }
                if !executed_range.contains(&idx) {
                    let dropped: Vec<_> = case
                        .consequent(ast)
                        .iter()
                        .map(|id| ast.get_node_in_sub_range(id))
                        .collect();
                    equiv::record_removed_stmt_reads(
                        ast,
                        &dropped,
                        &self.candidates.local_references,
                        &mut removed,
                    );
                }
            }
        }
        if kept_stmts.is_empty() {
            return Some(ast.stmt_empty_statement(span));
        }
        let body = ast.add_sub_range(kept_stmts.drain(..));
        let block = ast.block_statement(span, body);
        if self.options.blocks {
            self.compress_held_block(ast, block);
        }
        Some(Stmt::BlockStatement(block))
    }

    /// Rewrites a two-clause `switch` statement into an `if` statement when it
    /// has either:
    /// - one `case` and one `default` without fallthrough (`switch (x) { case
    ///   a: A; break; default: B }` or `default` first), or
    /// - two `case` clauses where the first falls directly through into the
    ///   second (`switch (x) { case a: case b: B }`) for a simple repeatable
    ///   discriminant.
    fn simplify_two_case_switch(
        &mut self,
        ast: &mut Ast<'_>,
        span: Span,
        statement: swc_next_ecma_ast::SwitchStatement,
    ) -> Option<Stmt> {
        let cases = statement.cases(ast);
        let mut iter = cases.iter();
        let first = ast.get_node_in_sub_range(iter.next()?);
        let second = ast.get_node_in_sub_range(iter.next()?);
        let first_cons = first.consequent(ast);
        let second_cons = second.consequent(ast);
        let disc = statement.discriminant(ast);

        match (first.test(ast), second.test(ast)) {
            (Some(test), None) | (None, Some(test)) => {
                let first_last = first_cons
                    .len()
                    .checked_sub(1)
                    .and_then(|i| first_cons.get_node(ast, i))?;
                if !statements::always_jumps(ast, first_last) {
                    return None;
                }
                let first_len = if tails::is_unlabeled_break(ast, first_last) {
                    first_cons.len() - 1
                } else {
                    first_cons.len()
                };
                let first_stmts: Vec<_> = first_cons
                    .iter()
                    .take(first_len)
                    .map(|id| ast.get_node_in_sub_range(id))
                    .collect();
                let second_stmts: Vec<_> = second_cons
                    .iter()
                    .map(|id| ast.get_node_in_sub_range(id))
                    .collect();
                if first_stmts.iter().any(|&s| dead_code::is_lexical(ast, s))
                    || second_stmts.iter().any(|&s| dead_code::is_lexical(ast, s))
                {
                    return None;
                }
                let first_range = ast.add_sub_range(first_stmts);
                if tails::has_unlabeled_switch_break(ast, first_range)
                    || tails::has_unlabeled_switch_break(ast, second_cons)
                {
                    return None;
                }
                let second_range = ast.add_sub_range(second_stmts);
                let (then_range, else_range) = if first.test(ast).is_some() {
                    (first_range, second_range)
                } else {
                    (second_range, first_range)
                };
                let cmp_bin = ast.binary_expression(span, disc, test, BinaryOperator::StrictEqual);
                self.compress_binary(ast, cmp_bin);
                let mut cmp_expr = Expr::BinaryExpression(cmp_bin);
                if self.options.evaluate
                    && let Some(folded) = self.fold_binary(ast, cmp_expr, cmp_bin)
                {
                    cmp_expr = folded;
                }
                let then_block = ast.block_statement(span, then_range);
                let else_block = ast.block_statement(span, else_range);
                if self.options.blocks {
                    self.compress_held_block(ast, then_block);
                    self.compress_held_block(ast, else_block);
                }
                let if_stmt = ast.if_statement(
                    span,
                    cmp_expr,
                    Stmt::BlockStatement(then_block),
                    Some(Stmt::BlockStatement(else_block)),
                );
                if self.options.blocks {
                    statements::unwrap_if(ast, if_stmt);
                }
                let if_node = Stmt::IfStatement(if_stmt);
                if let Some(replacement) = self.compress_if(ast, if_node) {
                    let replacement = if self.options.side_effects || self.options.negate_iife {
                        self.drop_statement_values(ast, replacement)
                            .unwrap_or(replacement)
                    } else {
                        replacement
                    };
                    return Some(replacement);
                }
                Some(if_node)
            }
            (Some(t0), Some(t1)) if first_cons.is_empty() && !second_cons.is_empty() => {
                if tails::has_unlabeled_switch_break(ast, second_cons)
                    || second_cons
                        .iter()
                        .any(|id| dead_code::is_lexical(ast, ast.get_node_in_sub_range(id)))
                {
                    return None;
                }
                let disc_inner = skip_parentheses(ast, disc);
                let disc_dup = match ast.expr_data(disc_inner) {
                    ExprData::ThisExpression(_) if self.this_stable() => {
                        ast.expr_this_expression(disc_inner.span(ast))
                    }
                    ExprData::IdentifierReference(ident)
                        if (self.candidates.stable_bases.contains(disc_inner.node_id())
                            || (self
                                .candidates
                                .local_references
                                .contains(disc_inner.node_id())
                                && !may_have_side_effects(ast, t0)))
                            && ident.name(ast).len() <= 10 =>
                    {
                        let orig_id = disc_inner.node_id();
                        self.candidates.collapse.invalidate_read(orig_id);
                        let dup =
                            ast.expr_identifier_reference(disc_inner.span(ast), ident.name(ast));
                        let dup_id = dup.node_id();
                        self.candidates.inline.record_cloned_read(orig_id, dup_id);
                        if self.candidates.local_references.contains(orig_id) {
                            self.candidates.local_references.insert(dup_id);
                        }
                        if self.candidates.collapse.is_stable(orig_id) {
                            self.candidates.collapse.mark_stable(dup_id);
                        }
                        dup
                    }
                    _ => return None,
                };
                let cmp0_bin = ast.binary_expression(span, disc, t0, BinaryOperator::StrictEqual);
                self.compress_binary(ast, cmp0_bin);
                let mut cmp0 = Expr::BinaryExpression(cmp0_bin);
                if self.options.evaluate
                    && let Some(folded) = self.fold_binary(ast, cmp0, cmp0_bin)
                {
                    cmp0 = folded;
                }
                let cmp1_bin =
                    ast.binary_expression(span, disc_dup, t1, BinaryOperator::StrictEqual);
                self.compress_binary(ast, cmp1_bin);
                let mut cmp1 = Expr::BinaryExpression(cmp1_bin);
                if self.options.evaluate
                    && let Some(folded) = self.fold_binary(ast, cmp1, cmp1_bin)
                {
                    cmp1 = folded;
                }
                let test = conditionals::chain(ast, span, cmp0, cmp1, LogicalOperator::Or);
                let block = ast.block_statement(span, second_cons);
                if self.options.blocks {
                    self.compress_held_block(ast, block);
                }
                let if_stmt = ast.if_statement(span, test, Stmt::BlockStatement(block), None);
                if self.options.blocks {
                    statements::unwrap_if(ast, if_stmt);
                }
                let if_node = Stmt::IfStatement(if_stmt);
                if let Some(replacement) = self.compress_if(ast, if_node) {
                    let replacement = if self.options.side_effects || self.options.negate_iife {
                        self.drop_statement_values(ast, replacement)
                            .unwrap_or(replacement)
                    } else {
                        replacement
                    };
                    return Some(replacement);
                }
                Some(if_node)
            }
            _ => None,
        }
    }

    /// Simplifies `try` statements with an empty `finally` block or an empty
    /// `try` block (when the unreachable `catch` has no hoisted declarations).
    pub(super) fn simplify_try(
        &mut self,
        ast: &mut Ast<'_>,
        span: Span,
        statement: swc_next_ecma_ast::TryStatement,
    ) -> Option<Stmt> {
        if (self.options.blocks || self.options.dead_code)
            && let Some(finalizer) = statement.finalizer(ast)
            && finalizer.body(ast).is_empty()
        {
            if statement.handler(ast).is_some() {
                statement.set_finalizer(ast, None);
            } else {
                return Some(Stmt::BlockStatement(statement.block(ast)));
            }
        }
        if self.options.dead_code && statement.block(ast).body(ast).is_empty() {
            if let Some(handler) = statement.handler(ast) {
                let handler_body = handler.body(ast).body(ast);
                if tails::has_hoisted_decls(ast, handler_body) {
                    return None;
                }
                let stmts: Vec<_> = handler_body
                    .iter()
                    .map(|id| ast.get_node_in_sub_range(id))
                    .collect();
                equiv::record_removed_stmt_reads(
                    ast,
                    &stmts,
                    &self.candidates.local_references,
                    &mut self.removed_reads.borrow_mut(),
                );
            }
            return Some(match statement.finalizer(ast) {
                Some(finalizer) => Stmt::BlockStatement(finalizer),
                None => ast.stmt_empty_statement(span),
            });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{minify_stable, no_mangle};
    use crate::{CompressOptions, MinifierOptions};

    #[test]
    fn switch_and_try_simplification() {
        let no_mangle = no_mangle();

        let output = minify_stable(
            "function f(x){switch(x){case 1:a();break;default:}}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x){x===1&&a()}");

        let output = minify_stable(
            "function f(x){switch(x){case 1:a();break;case 2:}}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x){x===1&&a()}");

        let output = minify_stable(
            "function f(x){switch(x){case 1:case 2:default:a()}}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x){a()}");

        let output = minify_stable("function f(x){switch(x){}}", &no_mangle);
        assert_eq!(output, "function f(x){}");

        let output = minify_stable("function f(){switch(g()){}}", &no_mangle);
        assert_eq!(output, "function f(){g()}");

        let output = minify_stable("function f(){switch(g()){default:a()}}", &no_mangle);
        assert_eq!(output, "function f(){g(),a()}");

        let output = minify_stable(
            "function f(x){switch(x){case 1:if(y)break;a()}}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x){switch(x){case 1:if(y)break;a()}}");

        let output = minify_stable(
            "function f(x){switch(x){case 1:default:a();break;case 1:b()}}",
            &no_mangle,
        );
        assert_eq!(
            output,
            "function f(x){switch(x){case 1:default:a();break;case 1:b()}}"
        );

        let input = "function f(x){switch(x){default:return 2;case 1:}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){if(x!==1)return 2}");

        let no_conditionals = MinifierOptions {
            compress: Some(CompressOptions {
                conditionals: false,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        let output = minify_stable(input, &no_conditionals);
        assert_eq!(output, "function f(x){switch(x){default:return 2;case 1:}}");

        let input = "function f(x){switch(x){case'a':return 1;default:return 2}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){return x===\"a\"?1:2}");

        let input = "function f(x){switch(x){case 1:a();break;default:b()}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){x===1?a():b()}");

        let input = "function f(x){switch(x){default:b();break;case 1:a()}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){x===1?a():b()}");

        let input = "function f(x){switch(x){case 1:a();default:b()}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){switch(x){case 1:a();default:b()}}");

        let input = "function f(x){switch(x){case 1:if(y)break;a();break;default:b()}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(
            output,
            "function f(x){switch(x){case 1:if(y)break;a();break;default:b()}}"
        );

        let input = "function f(x){switch(x){case 1:case 2:a()}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){x!==1&&x!==2||a()}");

        let input = "function f(){switch(g()){case 1:case 2:a()}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(){switch(g()){case 1:case 2:a()}}");

        let output = minify_stable(
            "function f(){var x=g();switch(x){case 1:case 2:hit()}}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){var x=g();x!==1&&x!==2||hit()}");

        let output = minify_stable(
            "(function(x){switch(x){case 1:case 2:hit()}})(2)",
            &no_mangle,
        );
        assert_eq!(output, "hit();");

        let output = minify_stable(
            "(function(x){switch(x){case 1:case 2:hit()}})(g())",
            &no_mangle,
        );
        assert_eq!(output, "(x=>{x!==1&&x!==2||hit()})(g());");

        let input = "function f(){switch(1){case 0:a();break;case 1:b();break;default:c()}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(){b()}");

        let input = "function f(){switch(2){case 0:a();break;case 1:b();break;default:c()}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(){c()}");

        let input = "function f(){switch(1){case 0:a();break;case 1:b();case 2:c()}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(){b(),c()}");

        let input = "function f(){switch(1){case 0:var v=1;case 1:use(v)}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(
            output,
            "function f(){switch(1){case 0:var v=1;case 1:use(v)}}"
        );

        let input = "function f(){switch(0){case 0:return()=>v;case 1:let v=1}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(
            output,
            "function f(){switch(0){case 0:return()=>v;case 1:let v=1}}"
        );

        let input = "function f(){switch(NaN){case NaN:a();break;default:b()}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(){b()}");

        let input = "function f(x){switch(log(x)){default:let x=next();use(x);use(x)}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){log(x);{let x=next();use(x),use(x)}}");

        let input = "function f(x){switch(0){case(g=()=>x),0:let x=1;use(x)}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(
            output,
            "function f(x){switch(0){case g=()=>x,0:let x=1;use(x)}}"
        );

        let input = "function f(x){switch(x){case 1:return-1;default:return-1}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){return-1}");

        let output = minify_stable("function f(){try{a()}finally{}}", &no_mangle);
        assert_eq!(output, "function f(){a()}");

        let output = minify_stable("function f(){try{a()}catch(e){b(e)}finally{}}", &no_mangle);
        assert_eq!(output, "function f(){try{a()}catch(e){b(e)}}");

        let output = minify_stable("function f(){try{}catch(e){b(e)}finally{c()}}", &no_mangle);
        assert_eq!(output, "function f(){c()}");

        let output = minify_stable("function f(){try{}catch(e){b(e)}}", &no_mangle);
        assert_eq!(output, "function f(){}");

        let output = minify_stable("function f(){try{}catch(e){var x=1}return x}", &no_mangle);
        assert_eq!(output, "function f(){try{}catch{var x=1}return x}");
    }
}
