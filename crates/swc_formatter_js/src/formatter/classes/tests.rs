use super::*;
use crate::formatter::test_support::{assert_output_after_claims, with_first_statement};
use swc_next_ecma_ast::DeclData;

fn with_class(source: &str, check: impl Fn(&mut Formatter<'_, '_>, Class)) {
    with_first_statement(source, |base, statement| {
        let ast = base.ast;
        let StmtData::Declaration(declaration) = ast.stmt_data(statement) else {
            panic!("expected a declaration")
        };
        let DeclData::Class(class) = ast.decl_data(declaration) else {
            panic!("expected a class")
        };
        for claimed in 0..=ast.comments().len() {
            let mut formatter = Formatter::new(ast, base.options, base.allocator);
            formatter
                .comments
                .claim(&ast.comments()[..claimed])
                .unwrap();
            check(&mut formatter, class);
        }
    });
}

#[test]
fn class_name_ownership() {
    let source = r"class /* prettier-ignore */ S\u0065rvice {}";
    assert_output_after_claims(source, r"S\u0065rvice");

    with_class("abstract /* class */ class Service {}", |f, class| {
        let PreparedClassHead::Source(head) = f.prepare_class(class, None).unwrap().head else {
            panic!("expected a class header")
        };
        assert_eq!(
            &f.ast.source()[..head.keyword_end as usize],
            "abstract /* class */ class"
        );
    });
}

#[test]
fn heritage_keyword_ownership() {
    let source = "class Derived extends /* prettier-ignore */ make(  Base  ) {}";
    assert_output_after_claims(source, "make(  Base  )");

    let source = "class Derived implements /* prettier-ignore */ Contract<  T  > {}";
    assert_output_after_claims(source, "Contract<  T  >");
}

#[test]
fn class_body_ownership() {
    let source = "class Service /* prettier-ignore */ { field   = 1; /* inside */ }";
    assert_output_after_claims(source, "field   = 1;");

    let source = "class Service\n// prettier-ignore\n{ field   = 1; }";
    assert_output_after_claims(source, "field   = 1;");

    let source = "class C { a=1+2\n// prettier-ignore\n; b=3+4; }";
    assert_output_after_claims(source, "b=3+4;");

    let source = "class C { a=1+2 // prettier-ignore\n; b=3+4; }";
    assert_output_after_claims(source, "a=1+2;");
}

#[test]
fn superclass_comment_ownership() {
    with_class(
        "class Derived extends ((makeBase() /* tail */)) {}",
        |f, class| {
            let PreparedClassHead::Source(head) = f.prepare_class(class, None).unwrap().head else {
                panic!("expected a class header")
            };
            assert!(matches!(
                head.heritage.unwrap().comments,
                SuperclassComments::Operand
            ));
            assert!(head.layout.grouped());
        },
    );
}

#[test]
fn computed_member_prefix() {
    let source = "class Service { public /* prettier-ignore */ readonly [key]: T; }";
    with_class(source, |f, class| {
        let member = f.class_body_first_member(class.body(f.ast)).unwrap();
        let ClassElementData::PropertyDefinition(field) = f.ast.class_element_data(member) else {
            panic!("expected a field")
        };
        let parts = f
            .source_class_member_prefix_at(
                ClassMemberPrefixOwner::Field(field),
                field.span(f.ast).start,
            )
            .unwrap()
            .unwrap();
        assert!(parts.member.is_source());
        assert_eq!(
            parts.opening.unwrap() as usize,
            source.find("[key]").unwrap()
        );
    });
    assert_output_after_claims(source, "[key]");

    let source = "class Service { public /* [ */ async [key]() {} }";
    assert_output_after_claims(source, "async");
}

#[test]
fn class_opening_ownership() {
    let source = "class Service { /* prettier-ignore */ field = build(  value  ); }";
    assert_output_after_claims(source, "build(  value  )");

    let source = "class Service { /* prettier-ignore */  /* inside */ }";
    assert_output_after_claims(source, "  ");
}

#[test]
fn class_member_gap() {
    let source = "class Service { a = 1; /* tail */\n/* next */ [key]() {} }";
    assert_output_after_claims(source, "[key]()");

    let source = "class Service { a = build() // last\n}";
    assert_output_after_claims(source, "build()");
}

#[test]
fn static_block_ownership() {
    let source = "class Service { static /* prettier-ignore */ { build(  value  ); } }";
    assert_output_after_claims(source, "build(  value  )");

    let source = "class Service { static /* prettier-ignore */ {  /* inside */ } }";
    assert_output_after_claims(source, "{  ");
}

#[test]
fn field_suffix_ownership() {
    let source = "class Service { value\n/* prettier-ignore */\n?: Box<  Value  >; }";
    assert_output_after_claims(source, "Box<  Value  >");

    let source = "class Service { [first  +  second] /* prettier-ignore */ ?: Box<Value>; }";
    assert_output_after_claims(source, "first  +  second");

    let source = "class Service { [key\n/* prettier-ignore */\n]: Box<  Value  >; }";
    assert_output_after_claims(source, "Box<  Value  >");
}

#[test]
fn field_initializer_ownership() {
    let source = "class Service { field = /* prettier-ignore */ build(  value  ); }";
    assert_output_after_claims(source, "build(  value  )");

    let source = "class Service { field = build(  value  )\n/* prettier-ignore */\n; }";
    assert_output_after_claims(source, "build(  value  )");

    let source = "class Service { field /* = */ = /* prettier-ignore */ build(  value  ); }";
    assert_output_after_claims(source, "build(  value  )");
}
