use swc_next_ecma_ast::TsTypeData;

use super::*;
use crate::formatter::test_support::{
    assert_output_after_claims, with_asserted_type, with_first_statement,
};

fn check_member(
    source: &str,
    mode: ContentMode,
    expected_output: Option<&str>,
    check: impl Fn(&Formatter<'_, '_>, &MemberContent<'_>),
) {
    with_asserted_type(source, |formatter, node| {
        let ast = formatter.ast;
        let TsTypeData::TsTypeLiteral(literal) = ast.ts_type_data(node) else {
            panic!("expected type literal")
        };
        let node = ast.get_node_in_sub_range(literal.members(ast).first().unwrap());
        let member = MemberHandle {
            node,
            data: ast.ts_type_element_data(node),
        };
        let body_end = literal.span(ast).end - 1;
        let comments = ast.comments();
        for claimed in 0..=comments.len() {
            let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
            let prepared = f.prepare_type_member(member, None, body_end, mode).unwrap();
            f.comments.claim(&comments[..claimed]).unwrap();
            let after = f.prepare_type_member(member, None, body_end, mode).unwrap();
            check(&f, &after.content);
            let printed = print_member(&mut f, prepared, claimed);
            if let Some(expected) = expected_output {
                assert!(printed.contains(expected), "{printed}");

                let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
                f.comments.claim(&comments[..claimed]).unwrap();
                let printed = print_member(&mut f, after, claimed);
                assert!(printed.contains(expected), "{printed}");
            }
        }
    });
}

fn print_member<'ast>(
    formatter: &mut Formatter<'ast, '_>,
    member: PreparedMember<'ast>,
    claimed: usize,
) -> String {
    let mut writer = Writer::new(formatter.allocator);
    let tail = formatter
        .format_type_member(member, PropertyKeyQuoting::AsNeeded, 0, &mut writer)
        .unwrap();
    formatter.format_expression_tail(tail, &mut writer).unwrap();
    assert!(formatter.comments.first().is_none());
    let output = writer.finish().print(formatter.options.into());
    for (index, comment) in formatter.ast.comments().iter().enumerate() {
        assert_eq!(
            output.matches(formatter.source(comment.span)).count(),
            usize::from(index >= claimed),
        );
    }
    output
}

fn check_property(source: &str, source_key: bool, value: Option<&str>) {
    check_member(source, ContentMode::Formatted, None, |f, content| {
        let MemberContent::Property(property) = content else {
            panic!("expected property")
        };
        assert_eq!(property.key.mode == ContentMode::Verbatim, source_key);
        let owner = property
            .annotation
            .as_ref()
            .and_then(|(node, _)| node.source_owner);
        assert_eq!(owner.map(|node| f.source(node.span(f.ast))), value);
    });
}

#[test]
fn property_signatures() {
    check_property(
        "value as { name?: /* prettier-ignore */ N . T };",
        false,
        Some("N . T"),
    );

    check_property(
        "value as { name /* prettier-ignore */ ?: N . T };",
        true,
        None,
    );

    check_property(
        "value as { [name /* prettier-ignore */]?: N . T };",
        true,
        None,
    );

    check_property("value as { [name /* prettier-ignore */]? };", true, None);

    check_property(
        "value as { name /* fake ?: */ ? /* before */ : /* after */ N.T };",
        false,
        None,
    );

    check_member(
        "value as { name /* inside */ ?: N . T };",
        ContentMode::Verbatim,
        None,
        |_, content| assert!(matches!(content, MemberContent::Source(_))),
    );
}

fn check_signature(source: &str, target: Option<&str>, parameter_output: Option<&str>) {
    check_member(
        source,
        ContentMode::Formatted,
        parameter_output,
        |f, content| {
            let ast = f.ast;
            let mut selected = Vec::new();
            match content {
                MemberContent::Source(span) => selected.push(f.source(*span)),
                MemberContent::Signature(signature) => {
                    if let Some(key) = &signature.key
                        && key.mode == ContentMode::Verbatim
                    {
                        selected.push(f.source(key.computed.unwrap_or_else(|| key.node.span(ast))));
                    }
                    if let Some((generic, ContentMode::Verbatim, _)) = &signature.generics {
                        selected.push(f.source(generic.span(ast)));
                    }
                    if let Some(result) = &signature.result {
                        match result.content {
                            AnnotationContent::Wrapper(node) => {
                                selected.push(f.source(node.span(ast)))
                            }
                            AnnotationContent::Type(node) => {
                                if let Some(owner) = node.source_owner {
                                    selected.push(f.source(owner.span(ast)));
                                }
                            }
                        }
                    }
                }
                _ => panic!("expected a signature"),
            }
            assert_eq!(selected, target.as_slice());
        },
    );
}

#[test]
fn member_signatures() {
    check_signature(
        "value as { run? /* prettier-ignore */ (v /* nested */:  T): R };",
        None,
        Some(":  T"),
    );

    check_signature(
        "value as { [run] /* prettier-ignore */\n?(v:  T): R };",
        Some("[run]"),
        Some(": T"),
    );

    check_signature(
        "value as { new /* prettier-ignore */ <X>(v:  T): R };",
        Some("<X>"),
        Some(": T"),
    );

    check_signature(
        "value as { <X>\n/* prettier-ignore */\n(): R };",
        Some(": R"),
        None,
    );

    check_signature(
        "value as { new /* prettier-ignore */ () };",
        Some("new /* prettier-ignore */ ()"),
        None,
    );

    check_signature(
        "value as { run /* fake ? */ ? /* note */ (v:  T): R };",
        None,
        Some(": T"),
    );
}

#[test]
fn index_signature_opening() {
    check_member(
        "value as { readonly /* [ */ [key: string]: number };",
        ContentMode::Formatted,
        None,
        |formatter, member| {
            let MemberContent::Index(index) = member else {
                panic!("expected an index signature");
            };
            assert_eq!(
                formatter.source(Span::new(index.opening, index.opening + 4)),
                "[key"
            );
        },
    );
}

#[test]
fn empty_member_body() {
    assert_output_after_claims("type Shape = { /* prettier-ignore */     };", "     }");

    assert_output_after_claims("type T = { // note\n };", "\n}");

    assert_output_after_claims("interface T { /* note */ }", "\n}");
}

fn check_ending(source: &str, expected: &str) {
    with_asserted_type(source, |formatter, node| {
        let ast = formatter.ast;
        let TsTypeData::TsTypeLiteral(literal) = ast.ts_type_data(node) else {
            panic!("expected type literal")
        };
        let node = ast.get_node_in_sub_range(literal.members(ast).first().unwrap());
        let member = MemberHandle {
            node,
            data: ast.ts_type_element_data(node),
        };
        let comments = ast.comments();
        for claimed in 0..=comments.len() {
            let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
            f.comments.claim(&comments[..claimed]).unwrap();
            let prepared = f
                .prepare_type_member(
                    member,
                    None,
                    literal.span(ast).end - 1,
                    ContentMode::Formatted,
                )
                .unwrap();
            let owner = match prepared.content {
                MemberContent::Source(span) => span,
                MemberContent::Property(property) => property
                    .annotation
                    .unwrap()
                    .0
                    .source_owner
                    .unwrap()
                    .span(ast),
                MemberContent::Signature(signature) => match signature.result.unwrap().content {
                    AnnotationContent::Type(node) => node.source_owner.unwrap().span(ast),
                    AnnotationContent::Wrapper(node) => node.span(ast),
                },
                MemberContent::Index(index) => match index.result.content {
                    AnnotationContent::Type(node) => node.source_owner.unwrap().span(ast),
                    AnnotationContent::Wrapper(node) => node.span(ast),
                },
            };
            assert_eq!(f.source(owner), expected);
            let mut writer = Writer::new(f.allocator);
            f.format_type_literal_body(literal, TypeLayout::Root, &mut writer)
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

#[test]
fn member_endings() {
    check_ending("value as { name?: N . T /* prettier-ignore */; };", "N . T");

    check_ending(
        "value as { name? /* prettier-ignore */; };",
        "name? /* prettier-ignore */;",
    );

    check_ending(
        "value as { read(): N . T /* prettier-ignore */; };",
        "N . T",
    );

    check_ending(
        "value as { [k: string]: N . T /* prettier-ignore */; };",
        "N . T",
    );

    let source = "declare class S { [key: string]: N . T\n/* prettier-ignore */\n; }";
    with_first_statement(source, |formatter, _| {
        let ast = formatter.ast;
        for claimed in 0..=ast.comments().len() {
            let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
            f.comments.claim(&ast.comments()[..claimed]).unwrap();
            let mut writer = Writer::new(f.allocator);
            f.format_program(&mut writer).unwrap();
            let printed = writer.finish().print(formatter.options.into());
            assert!(printed.contains("N . T"));
            assert_eq!(
                printed.matches("/* prettier-ignore */").count(),
                ast.comments().len() - claimed
            );
        }
    });
}

fn check(source: &str, copy_parameter: bool, copy_return: bool) {
    with_asserted_type(source, |formatter, node| {
        let ast = formatter.ast;
        let TsTypeData::TsTypeLiteral(literal) = ast.ts_type_data(node) else {
            panic!("expected type literal")
        };
        let member = ast.get_node_in_sub_range(literal.members(ast).first().unwrap());
        let TsTypeElementData::TsIndexSignature(index) = ast.ts_type_element_data(member) else {
            panic!("expected index signature")
        };
        let comments = ast.comments();
        for claimed in 0..=comments.len() {
            let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
            let prepared = f.prepare_index_signature(index).unwrap();
            f.comments.claim(&comments[..claimed]).unwrap();
            let after = f.prepare_index_signature(index).unwrap();
            assert_eq!(after.closing, prepared.closing);
            assert_eq!(after.source_tail.is_some(), copy_parameter);
            assert_eq!(
                matches!(after.result.content, AnnotationContent::Wrapper(_)),
                copy_return
            );
            let mut writer = Writer::new(f.allocator);
            let tail = f.format_index_signature(prepared, &mut writer).unwrap();
            f.format_expression_tail(tail, &mut writer).unwrap();
            assert!(f.comments.first().is_none());
            let printed = writer.finish().print(f.options.into());
            for (i, c) in comments.iter().enumerate() {
                assert_eq!(
                    printed.matches(f.source(c.span)).count(),
                    usize::from(i >= claimed)
                );
            }
        }
    });
}

#[test]
fn index_signature_closing() {
    check(
        "value as { [key /* nested */: string /* prettier-ignore */]: User };",
        true,
        false,
    );

    check(
        "value as { [key: string\n/* prettier-ignore */\n]: N /* nested */ . User };",
        false,
        true,
    );

    check(
        "value as { [key: string /* fake ] */ /* tail */]: User };",
        false,
        false,
    );
}
