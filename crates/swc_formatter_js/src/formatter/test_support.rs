//! Claiming a comment prefix varies emission progress while the source and AST stay fixed.

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Expr, ExprData, Lang, Stmt, StmtData, TsType};
use swc_next_ecma_parser::Options as ParserOptions;

use super::Formatter;
use crate::document::Writer;
use crate::{EcmaDocumentProducer, FormatOptions};

pub(super) fn with_first_statement<T>(
    source: &str,
    check: impl FnOnce(&mut Formatter<'_, '_>, Stmt) -> T,
) -> T {
    with_first_statement_in(source, Lang::Ts, check)
}

pub(super) fn with_first_statement_in<T>(
    source: &str,
    lang: Lang,
    check: impl FnOnce(&mut Formatter<'_, '_>, Stmt) -> T,
) -> T {
    let allocator = Allocator::new();
    let parser = ParserOptions {
        lang,
        ..Default::default()
    };
    let parsed = EcmaDocumentProducer::new(parser)
        .parse(&allocator, source)
        .unwrap();
    // SAFETY: The formatter only reads handles from this unmodified AST.
    let ast = unsafe { parsed.ast() };
    let first = ast.root_program().body(ast).iter().next().unwrap();
    let mut formatter = Formatter::new(ast, FormatOptions::prettier(), &allocator);
    check(&mut formatter, ast.get_node_in_sub_range(first))
}

pub(super) fn with_statement_claims(source: &str, check: impl Fn(&Formatter<'_, '_>, Stmt)) {
    with_first_statement(source, |f, statement| {
        check(f, statement);
        for _ in f.ast.comments() {
            f.comments.take(1);
            check(f, statement);
        }
    });
}

pub(super) fn assert_output_after_claims(source: &str, expected: &str) {
    assert_output_after_claims_in(source, Lang::Ts, expected)
}

pub(super) fn assert_output_after_claims_in(source: &str, lang: Lang, expected: &str) {
    with_first_statement_in(source, lang, |base, _| {
        let comments = base.ast.comments();
        for claimed in 0..=comments.len() {
            let mut formatter = Formatter::new(base.ast, base.options, base.allocator);
            formatter.comments.claim(&comments[..claimed]).unwrap();
            let mut writer = Writer::new(base.allocator);
            formatter.format_program(&mut writer).unwrap();
            let output = writer.finish().print(base.options.into());
            assert!(output.contains(expected), "{output}");
            for comment in comments {
                let text = base.source(comment.span);
                let remaining = comments[claimed..]
                    .iter()
                    .filter(|other| base.source(other.span) == text)
                    .count();
                assert_eq!(output.matches(text).count(), remaining);
            }
        }
    });
}

pub(super) fn with_first_expression<T>(
    source: &str,
    check: impl FnOnce(&mut Formatter<'_, '_>, Expr) -> T,
) -> T {
    with_first_statement(source, |formatter, statement| {
        let StmtData::ExpressionStatement(statement) = formatter.ast.stmt_data(statement) else {
            panic!("expected an expression statement")
        };
        check(formatter, statement.expression(formatter.ast))
    })
}

pub(super) fn with_asserted_type<T>(
    source: &str,
    check: impl FnOnce(&mut Formatter<'_, '_>, TsType) -> T,
) -> T {
    with_first_expression(source, |formatter, expression| {
        let ast = formatter.ast;
        let ExprData::TsAsExpression(assertion) = ast.expr_data(expression) else {
            panic!("expected a type assertion");
        };
        check(formatter, assertion.type_annotation(ast))
    })
}

pub(super) fn check_each_claim<T: PartialEq + std::fmt::Debug>(
    formatter: &mut Formatter<'_, '_>,
    decision: impl Fn(&Formatter<'_, '_>) -> T,
) -> T {
    let expected = decision(formatter);
    for comment in formatter.ast.comments() {
        formatter
            .comments
            .claim(std::slice::from_ref(comment))
            .unwrap();
        assert_eq!(decision(formatter), expected);
    }
    expected
}
