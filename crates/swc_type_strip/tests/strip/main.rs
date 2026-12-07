use std::{
    borrow::Cow,
    panic::{AssertUnwindSafe, catch_unwind},
};

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{AstCtx, Lang, SourceType};
use swc_next_ecma_parser::{CommentMode, NoTokenParserConfig, Options, ParseReturn, Parser};
use swc_next_type_strip::{StripResult, strip_types};

fn parse<'a>(allocator: &'a Allocator, source: &'a str, lang: Lang) -> ParseReturn<'a> {
    let options = Options {
        source_type: SourceType::Unambiguous,
        lang,
        preserve_parens: true,
        comments: CommentMode::None,
        ..Options::default()
    };
    Parser::init(allocator, source, options, NoTokenParserConfig).parse()
}

#[track_caller]
fn assert_valid_javascript(source: &str, lang: Lang) {
    let lang = if lang == Lang::Tsx {
        Lang::Jsx
    } else {
        Lang::Js
    };
    let allocator = Allocator::default();
    let parsed = parse(&allocator, source, lang);
    assert!(parsed.diagnostics.is_empty());
}

#[track_caller]
fn assert_stripped_output<'a>(ast: &AstCtx<'a>, expected: &str) -> StripResult<'a> {
    let result = strip_types(ast);
    assert_eq!(
        result.code.encode_utf16().count(),
        ast.source().encode_utf16().count()
    );
    assert_eq!(result.code, expected);
    result
}

#[track_caller]
fn assert_strip_success(input: &str, expected: &str, lang: Lang) {
    let allocator = Allocator::default();
    let parsed = parse(&allocator, input, lang);
    assert!(parsed.diagnostics.is_empty());
    let result = assert_stripped_output(&parsed.ast, expected);
    assert!(result.unsupported_syntax.is_none());
    assert_valid_javascript(&result.code, lang);
}

#[track_caller]
fn assert_strip_error(input: &str, expected: &str, source_fragment: Option<&str>) {
    let allocator = Allocator::default();
    let parsed = parse(&allocator, input, Lang::Ts);
    assert!(parsed.diagnostics.is_empty());
    let result = assert_stripped_output(&parsed.ast, expected);
    let unsupported = result
        .unsupported_syntax
        .expect("expected unsupported syntax");
    if let Some(source_fragment) = source_fragment {
        let span = unsupported.span;
        assert_eq!(
            input.get(span.start as usize..span.end as usize),
            Some(source_fragment),
        );
    }
}

macro_rules! assert_strip {
    (lang: tsx, $input:expr, $expected:expr $(,)?) => {{
        $crate::assert_strip_success($input, $expected, $crate::Lang::Tsx);
    }};
    ($input:expr, $expected:expr $(,)?) => {{
        $crate::assert_strip_success($input, $expected, $crate::Lang::Ts);
    }};
}

macro_rules! assert_strip_with_error {
    ($input:expr, $expected:expr $(,)?) => {{
        $crate::assert_strip_error($input, $expected, None);
    }};
    ($input:expr, $expected:expr, at: $source_fragment:expr $(,)?) => {{
        $crate::assert_strip_error($input, $expected, Some($source_fragment));
    }};
}

mod annotations;
mod asi;
mod bindings;
mod classes;
mod declarations;
mod diagnostics;
mod expressions;
mod generics;
mod modules;

#[test]
fn unchanged_source_returns_borrowed_code() {
    let allocator = Allocator::default();
    let source = "const value = 1;";
    let parsed = parse(&allocator, source, Lang::Ts);
    let result = strip_types(&parsed.ast);

    assert!(parsed.diagnostics.is_empty());
    assert!(matches!(result.code, Cow::Borrowed(value) if value == source));
    assert!(result.unsupported_syntax.is_none());
    assert_valid_javascript(&result.code, Lang::Ts);
}

#[test]
fn stripped_source_returns_owned_code() {
    let allocator = Allocator::default();
    let parsed = parse(&allocator, "let value: number = 1;", Lang::Ts);
    let result = strip_types(&parsed.ast);

    assert!(parsed.diagnostics.is_empty());
    assert!(matches!(result.code, Cow::Owned(_)));
    assert_valid_javascript(&result.code, Lang::Ts);
}

#[test]
fn parser_diagnostics() {
    let allocator = Allocator::default();

    let source = "let value: = 1;";
    let parsed = parse(&allocator, source, Lang::Ts);
    let result = strip_types(&parsed.ast);
    assert!(!parsed.diagnostics.is_empty());
    assert!(matches!(result.code, Cow::Borrowed(value) if value == source));
    assert!(result.unsupported_syntax.is_none());

    let source = "let a:T;\nlet b:=1;\nlet c:=2;";
    let parsed = parse(&allocator, source, Lang::Ts);
    let result = strip_types(&parsed.ast);
    assert_eq!(parsed.diagnostics.len(), 1);
    assert!(matches!(result.code, Cow::Borrowed(value) if value == source));
    assert!(result.unsupported_syntax.is_none());
}

#[test]
fn language() {
    let allocator = Allocator::default();
    let source = "const element = <Component<Type> />;";
    let parsed = parse(&allocator, source, Lang::Ts);
    assert!(!parsed.diagnostics.is_empty());

    let parsed = parse(&allocator, source, Lang::Tsx);
    let result = strip_types(&parsed.ast);
    assert!(parsed.diagnostics.is_empty());
    assert!(result.unsupported_syntax.is_none());
    assert_valid_javascript(&result.code, Lang::Tsx);
}

#[test]
fn parentheses() {
    assert_strip!("(value) as Type;", "(value)        ;");
}

#[test]
fn comments() {
    assert_strip!(
        "/* lead */ let value: number = 1; // tail",
        "/* lead */ let value         = 1; // tail",
    );
}

#[test]
fn unsupported_lang_variants() {
    let allocator = Allocator::default();

    for lang in [Lang::Js, Lang::Jsx, Lang::Dts] {
        let parsed = parse(&allocator, "", lang);
        assert!(catch_unwind(AssertUnwindSafe(|| strip_types(&parsed.ast))).is_err());
    }
}
