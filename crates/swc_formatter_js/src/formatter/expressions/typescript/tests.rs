use super::{BinaryTypeExpression, ContentMode, ExprData, Formatter, GetSpan};
use crate::document::Writer;
use crate::formatter::expressions::{
    ExpressionContext, ExpressionPosition, ExpressionRightEdge, assert_statement_head,
};
use crate::formatter::test_support::{assert_output_after_claims, with_first_expression};

#[test]
fn type_operator_statement_heads() {
    assert_statement_head("(value) /* prettier-ignore */ as User;", true, "(");

    assert_statement_head("(value // note\n) satisfies User;", true, "(");

    assert_statement_head("(value) as User;", false, "value");

    assert_statement_head(
        "(value) satisfies /* prettier-ignore */ (User | Guest);",
        false,
        "value",
    );

    assert_statement_head("(42.00) as /* prettier-ignore */ const;", true, "(");
}

fn check_type_operator(source: &str, copy_left: bool, copy_right: Option<&str>) {
    with_first_expression(source, |formatter, expression| {
        let ast = formatter.ast;
        let operator = match ast.expr_data(expression) {
            ExprData::TsAsExpression(node) => BinaryTypeExpression::As(node),
            ExprData::TsSatisfiesExpression(node) => BinaryTypeExpression::Satisfies(node),
            _ => panic!("expected a type operator"),
        };
        let (left, right) = operator.operands(ast);
        let context = ExpressionContext::at(ExpressionPosition::Nested);
        let comments = ast.comments();
        for claimed in 0..=comments.len() {
            let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
            let prepared = f
                .prepare_binary_type_expression(left, right, operator, &context)
                .unwrap();
            f.comments.claim(&comments[..claimed]).unwrap();
            let after = f
                .prepare_binary_type_expression(left, right, operator, &context)
                .unwrap();
            assert_eq!(after.operand_mode() == ContentMode::Verbatim, copy_left);
            assert_eq!(
                after.annotation.source_owner.map(|n| f.source(n.span(ast))),
                copy_right
            );
            assert_eq!(
                after.annotation.source_head,
                prepared.annotation.source_head
            );

            let mut writer = Writer::new(f.allocator);
            let left_context = context.type_binary_operand(prepared.operand_mode());
            let tail = f
                .format_expression(left, left_context, &mut writer)
                .unwrap();
            let result = f
                .format_binary_type_expression_suffix(prepared, tail, &mut writer)
                .unwrap();
            f.format_expression_tail(result.pending, &mut writer)
                .unwrap();
            assert!(f.comments.first().is_none());
            let printed = writer.finish().print(f.options.into());
            for comment in comments {
                let text = f.source(comment.span);
                let remaining = comments[claimed..]
                    .iter()
                    .filter(|c| f.source(c.span) == text)
                    .count();
                assert_eq!(printed.matches(text).count(), remaining);
            }
        }
    });
}

#[test]
fn type_operator_comments() {
    check_type_operator(
        "(load(/* nested */ key)) /* as */ /* prettier-ignore */ as User;",
        true,
        None,
    );

    check_type_operator(
        "value satisfies /* prettier-ignore */ (User | /* nested */ Guest);",
        false,
        Some("User | /* nested */ Guest"),
    );

    check_type_operator("value /* prettier-ignore */ as N . Key;", true, None);

    check_type_operator(
        "value satisfies /* prettier-ignore */ N . Key;",
        false,
        Some("N . Key"),
    );

    check_type_operator("(42.00) as /* prettier-ignore */ const;", true, None);

    check_type_operator("(42.00) /* left */ as /* right */ const;", false, None);

    check_type_operator("(value) /* note */ satisfies /* note */ User;", false, None);
}

#[test]
fn expression_type_argument_comments() {
    use super::{AccessKind, ExpressionTypeArgumentPrefix};

    fn check(source: &str, copy_callee: bool, copy_arguments: bool) {
        with_first_expression(source, |formatter, expression| {
            let ast = formatter.ast;
            let data = match ast.expr_data(expression) {
                ExprData::ChainExpression(chain) => ast.expr_data(chain.expression(ast)),
                data => data,
            };
            let (callee, types, access) = match data {
                ExprData::CallExpression(call) => (
                    call.callee(ast),
                    call.type_arguments(ast).unwrap(),
                    if call.optional(ast) {
                        AccessKind::Optional
                    } else {
                        AccessKind::Ordinary
                    },
                ),
                ExprData::TsInstantiationExpression(node) => (
                    node.expression(ast),
                    node.type_arguments(ast),
                    AccessKind::Ordinary,
                ),
                _ => panic!("expected generic expression"),
            };
            let comments = ast.comments();
            for claimed in 0..=comments.len() {
                let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
                let before = f
                    .prepare_expression_type_arguments(callee, types, access)
                    .unwrap();
                f.comments.claim(&comments[..claimed]).unwrap();
                let after = f
                    .prepare_expression_type_arguments(callee, types, access)
                    .unwrap();
                assert_eq!(after.callee_mode == ContentMode::Verbatim, copy_callee);
                assert_eq!(after.mode == ContentMode::Verbatim, copy_arguments);
                assert_eq!(after.has_comments(), before.has_comments());
                if let ExpressionTypeArgumentPrefix::Formatted {
                    optional: Some(optional),
                    ..
                } = &after.prefix
                {
                    assert_eq!(optional.token.start as usize, source.rfind("?.").unwrap());
                }

                let mut writer = Writer::new(f.allocator);
                f.format_expression_type_arguments(before, None, &mut writer)
                    .unwrap();
                assert!(f.comments.first().is_none());
                let printed = writer.finish().print(f.options.into());
                for (index, comment) in comments.iter().enumerate() {
                    assert_eq!(
                        printed.matches(f.source(comment.span)).count(),
                        usize::from(index >= claimed)
                    );
                }
            }
        });
    }

    check("fn /* prettier-ignore */ <T /* nested */>;", false, true);

    check("fn /* prettier-ignore */\n?.<T>();", true, false);

    check("fn?. /* prettier-ignore */ <T>();", false, true);

    check("fn /* ?. */ ?. /* after */ <T>();", false, false);
}

#[test]
fn non_null_statement_heads() {
    assert_statement_head("(value // note\n)!;", true, "(");

    assert_statement_head("((value // note\n))!;", true, "(");

    assert_statement_head("(value /* note */)!;", false, "value");

    assert_statement_head("(value) /* prettier-ignore */ !;", true, "(");
}

#[test]
fn non_null_suffix_comments() {
    fn remaining_suffix(source: &str) -> String {
        with_first_expression(source, |formatter, expression| {
            let super::ExprData::TsNonNullExpression(node) = formatter.ast.expr_data(expression)
            else {
                panic!("expected a non-null assertion");
            };
            let first = &formatter.ast.comments()[..1];
            formatter.comments.claim(first).unwrap();
            let suffix = formatter.source_non_null(node).unwrap();
            let mut writer = Writer::new(formatter.allocator);
            formatter
                .format_source_non_null(suffix, None, &mut writer)
                .unwrap();
            writer.finish().print(formatter.options.into())
        })
    }

    assert_eq!(
        remaining_suffix("value /* ! */ /* note */ !;"),
        " /* note */!"
    );

    assert_eq!(
        remaining_suffix("value /* prettier-ignore */  /* ! */ !;"),
        "   /* ! */ !",
    );
}

fn copied_tail(source: &str) -> Option<String> {
    with_first_expression(source, |formatter, expression| {
        let mut writer = Writer::new(formatter.allocator);
        let context = ExpressionContext::at(ExpressionPosition::Nested);
        let output = formatter
            .format_expression_output(expression, context, &mut writer)
            .unwrap();
        match output.right_edge {
            ExpressionRightEdge::Closed | ExpressionRightEdge::CoveredClosing(_) => None,
            ExpressionRightEdge::SourceFenceCandidate(raw) => {
                Some(formatter.source(raw.span(formatter.ast)).to_owned())
            }
        }
    })
}

#[test]
fn shift_type_assertion_boundaries() {
    use super::{BinaryOperator, BinaryOperatorKind, OperandSide};

    fn check(source: &str, formatted_barrier: bool, raw_barrier: bool, copy_operand: bool) {
        with_first_expression(source, |formatter, expression| {
            let ast = formatter.ast;
            let ExprData::BinaryExpression(shift) = ast.expr_data(expression) else {
                panic!("expected a binary shift")
            };
            let data = formatter.expression_data(shift.right(ast));
            let ExprData::TsTypeAssertion(assertion) = data else {
                panic!("expected an angle assertion")
            };
            let context = ExpressionContext::at(ExpressionPosition::BinaryOperand {
                operator: BinaryOperatorKind::Binary(BinaryOperator::LeftShift),
                side: OperandSide::Right,
            });
            let comments = ast.comments();
            for claimed in 0..=comments.len() {
                let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
                f.comments.claim(&comments[..claimed]).unwrap();
                let prepared = f.prepare_type_assertion(assertion, context).unwrap();
                assert_eq!(prepared.grammar_barrier, formatted_barrier);
                assert_eq!(
                    f.source_shift_operand_needs_grammar_barrier(data, context)
                        .unwrap(),
                    raw_barrier
                );
                assert_eq!(prepared.operand.context.is_verbatim(), copy_operand);
                let mut writer = Writer::new(f.allocator);
                let output = f
                    .format_prepared_type_assertion(prepared.head, prepared.operand, &mut writer)
                    .unwrap();
                f.format_expression_tail(output.pending, &mut writer)
                    .unwrap();
                assert!(f.comments.first().is_none());
                let printed = writer.finish().print(f.options.into());
                for (index, comment) in comments.iter().enumerate() {
                    assert_eq!(
                        printed
                            .matches(f.source(comment.span).lines().next().unwrap())
                            .count(),
                        usize::from(index >= claimed)
                    );
                }
            }
        });
    }

    check(
        "value << ((<T /* fake >\n */>operand));",
        false,
        false,
        false,
    );

    check("value << ((<T> // operand\nvalue));", true, true, false);

    check("value << ((<T>`template`));", true, true, false);

    check(
        "value << ((<T> /* inline */ operand));",
        false,
        false,
        false,
    );

    check(
        "value << ((<T> /* prettier-ignore */ fn . field));",
        false,
        false,
        true,
    );

    check(
        "value << ((<T /* prettier-ignore */ >operand));",
        false,
        false,
        false,
    );

    check("value << ((<T>\noperand));", false, true, false);
}

#[test]
fn assertion_type_heads() {
    assert_output_after_claims("< /* prettier-ignore */ N . Type>value;", "N . Type");
    assert_output_after_claims("< /* note */ N . Type>value;", "N.Type");
}

#[test]
fn expression_right_edges() {
    assert_eq!(copied_tail("<T>client.get(/* options */).send();"), None);

    assert_eq!(
        copied_tail("value as /* prettier-ignore */ T?;").as_deref(),
        Some("T?")
    );

    assert_eq!(
        copied_tail("(value as /* prettier-ignore */ T?).method();"),
        None
    );

    assert_eq!(
        copied_tail("value as Left | /* prettier-ignore */ Right;").as_deref(),
        Some("Right")
    );

    assert_eq!(
        copied_tail("value as Left & /* prettier-ignore */ Right;").as_deref(),
        Some("Right")
    );

    assert_eq!(
        copied_tail("value as T extends U ? A : /* prettier-ignore */ B;").as_deref(),
        Some("B")
    );

    assert_eq!(
        copied_tail("value as () => /* prettier-ignore */ Result;").as_deref(),
        Some("Result")
    );
}
