use std::borrow::Cow;

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Decorator, GetSpan, NodeKind, Visit, VisitWith};
use swc_next_ecma_parser::{NoTokenParserConfig, Parser};
use swc_next_type_strip::{
    Lang, Options, Severity, SourceType, StripResult, strip_types, strip_types_in,
};

fn options(lang: Lang) -> Options {
    Options {
        source_type: SourceType::Unambiguous,
        lang,
    }
}

#[track_caller]
fn assert_valid_javascript(source: &str, lang: Lang) {
    let lang = if lang == Lang::Tsx {
        Lang::Jsx
    } else {
        Lang::Js
    };
    let allocator = Allocator::default();
    let parsed = Parser::init(
        &allocator,
        source,
        options(lang).into(),
        NoTokenParserConfig,
    )
    .parse();
    assert!(parsed.diagnostics.is_empty());
}

#[track_caller]
fn assert_stripped_output<'a>(input: &'a str, expected: &str, lang: Lang) -> StripResult<'a> {
    let result = strip_types(input, options(lang));
    assert_eq!(
        result.code.encode_utf16().count(),
        input.encode_utf16().count()
    );
    assert_eq!(result.code, expected);
    result
}

#[track_caller]
fn assert_strip_success(input: &str, expected: &str, lang: Lang) {
    let result = assert_stripped_output(input, expected, lang);
    assert!(result.diagnostics.is_empty());
    assert_valid_javascript(&result.code, lang);
}

#[track_caller]
fn assert_strip_error(input: &str, expected: &str, source_fragment: Option<&str>) {
    let result = assert_stripped_output(input, expected, Lang::Ts);
    assert_eq!(result.diagnostics.len(), 1);
    let diagnostic = &result.diagnostics[0];
    assert_eq!(diagnostic.severity, Severity::Error);
    if let Some(unsupported) = result.unsupported_syntax {
        assert_eq!(unsupported.span, diagnostic.span);
        assert_eq!(diagnostic.message, unsupported.kind.message());
    }
    if let Some(source_fragment) = source_fragment {
        let span = diagnostic.span;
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
    let source = "const value = 1;";
    let result = strip_types(source, options(Lang::Ts));

    assert!(matches!(result.code, Cow::Borrowed(value) if value == source));
    assert!(result.diagnostics.is_empty());
    assert_valid_javascript(&result.code, Lang::Ts);
}

#[test]
fn stripped_source_returns_owned_code() {
    let result = strip_types("let value: number = 1;", options(Lang::Ts));

    assert!(matches!(result.code, Cow::Owned(_)));
    assert_valid_javascript(&result.code, Lang::Ts);
}

#[test]
fn parser_error_returns_borrowed_code() {
    let source = "let value: = 1;";
    let result = strip_types(source, options(Lang::Ts));

    assert!(matches!(result.code, Cow::Borrowed(value) if value == source));
    assert!(!result.diagnostics.is_empty());
}

#[test]
fn parser_error_stops_processing() {
    let source = "let a:T;\nlet b:=1;\nlet c:=2;";
    let result = strip_types(source, options(Lang::Ts));

    assert!(matches!(result.code, Cow::Borrowed(value) if value == source));
    assert_eq!(result.diagnostics.len(), 1);
}

#[test]
fn language() {
    let source = "const element = <Component<Type> />;";
    let result = strip_types(source, options(Lang::Ts));
    assert!(!result.diagnostics.is_empty());

    let result = strip_types(source, options(Lang::Tsx));
    assert!(result.diagnostics.is_empty());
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
    let source = "const value = 1;";
    let result = strip_types(source, options(Lang::Js));
    assert!(matches!(result.code, Cow::Borrowed(value) if value == source));
    assert_eq!(result.diagnostics.len(), 1);
    assert_eq!(result.diagnostics[0].severity, Severity::Error);

    let result = strip_types(source, options(Lang::Jsx));
    assert!(matches!(result.code, Cow::Borrowed(value) if value == source));
    assert_eq!(result.diagnostics.len(), 1);
    assert_eq!(result.diagnostics[0].severity, Severity::Error);

    let source = "declare const value: number;";
    let result = strip_types(source, options(Lang::Dts));
    assert!(matches!(result.code, Cow::Borrowed(value) if value == source));
    assert_eq!(result.diagnostics.len(), 1);
    assert_eq!(result.diagnostics[0].severity, Severity::Error);
}

#[test]
fn strip_types_in_returns_the_input_ast() {
    struct Decorators<'ast> {
        ast: &'ast swc_next_ecma_ast::Ast<'ast>,
        spans: Vec<(u32, u32)>,
    }

    impl<'ast> Visit<'ast> for Decorators<'ast> {
        fn ast(&self) -> &swc_next_ecma_ast::Ast<'ast> {
            self.ast
        }

        fn visit_decorator(&mut self, node: Decorator) {
            let span = node.span(self.ast);
            self.spans.push((span.start, span.end));
            node.visit_children_with(self);
        }
    }

    let source = "@a class A { @b x: number = 1; @c.d() m(@e p) {} }";
    let allocator = Allocator::default();
    let output = strip_types_in(&allocator, source, options(Lang::Ts));
    assert_eq!(output.result, strip_types(source, options(Lang::Ts)));
    assert!(!output.has_parse_errors);

    // SAFETY: Only handles from this AST are used.
    let ast = unsafe { output.ast.as_ref().unwrap().ast() };
    assert_eq!(ast.source(), source);
    let mut decorators = Decorators {
        ast,
        spans: Vec::new(),
    };
    ast.root_program().visit_with(&mut decorators);
    decorators.spans.sort_unstable();
    assert_eq!(decorators.spans.len(), 4);
    assert_eq!(decorators.spans[0], (0, 2));

    // A scan of the node kind table finds the same nodes.
    let mut spans: Vec<_> = ast
        .node_ids_of_kind(NodeKind::Decorator)
        .map(|node_id| {
            let span = ast.span(node_id);
            (span.start, span.end)
        })
        .collect();
    spans.sort_unstable();
    assert_eq!(spans, decorators.spans);
    assert_eq!(ast.node_ids_of_kind(NodeKind::TsEnumDeclaration).count(), 0);
}

#[test]
fn strip_types_in_reports_parse_errors() {
    let allocator = Allocator::default();

    // A diagnostic for non-erasable syntax is not a parse error.
    let output = strip_types_in(&allocator, "enum E { A }", options(Lang::Ts));
    assert_eq!(output.result.diagnostics.len(), 1);
    assert!(output.result.unsupported_syntax.is_some());
    assert!(!output.has_parse_errors);
    assert!(output.ast.is_some());

    let output = strip_types_in(&allocator, "let value: = 1;", options(Lang::Ts));
    assert!(!output.result.diagnostics.is_empty());
    assert!(output.has_parse_errors);
    assert!(output.ast.is_some());

    // Unsupported languages are not parsed.
    let output = strip_types_in(&allocator, "const value = 1;", options(Lang::Js));
    assert_eq!(output.result.diagnostics.len(), 1);
    assert!(!output.has_parse_errors);
    assert!(output.ast.is_none());
}
