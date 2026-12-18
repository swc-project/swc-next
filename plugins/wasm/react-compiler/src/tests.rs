mod scopes;
mod stack;

use super::*;
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{IdentifierReference, Lang, VisitMut, VisitMutWith};
use swc_next_ecma_codegen::generate;
use swc_next_ecma_parser::{NoTokenParserConfig, Options, Parser};

fn parse<'a>(a: &'a Allocator, source: &'a str) -> AstCtx<'a> {
    let out = Parser::init(
        a,
        source,
        Options {
            lang: Lang::Tsx,
            ..Default::default()
        },
        NoTokenParserConfig,
    )
    .parse();
    assert!(out.diagnostics.is_empty());
    out.ast
}
fn compile_source(src: &str, options: PluginOptions) -> (TransformResult, String) {
    let a = Allocator::new();
    let mut ctx = parse(&a, src);
    let result = transform(&mut ctx, options).unwrap();
    let code = generate(&ctx, Default::default()).code;
    parse(&a, &code);
    (result, code)
}
#[test]
fn skip() {
    let src = "export function View() { 'use no memo'; return <div />; }";
    let (result, _) = compile_source(src, default_plugin_options());
    assert!(!result.changed);

    let src = "function useResource() { using r = open(); return <div>{r.name}</div>; }";
    let (result, _) = compile_source(src, default_plugin_options());
    assert!(!result.changed);
}
#[test]
fn composition() {
    struct Rename<'s, 'a>(&'s mut Ast<'a>);
    impl<'a> VisitMut<'a> for Rename<'_, 'a> {
        fn ast(&mut self) -> &mut Ast<'a> {
            self.0
        }
        fn visit_mut_identifier_reference(
            &mut self,
            n: IdentifierReference,
        ) -> Option<IdentifierReference> {
            if self.0.get_utf8(n.name(self.0)) == "before" {
                let name = self.0.add_utf8("after");
                n.set_name(self.0, name)
            }
            None
        }
    }
    let a = Allocator::new();
    let src = "export function Card() { return <article>{before()}</article>; }";
    let mut ctx = parse(&a, src);
    // SAFETY: Rename only interns a name in the input tree.
    ctx.root_program()
        .visit_mut_with(&mut Rename(unsafe { ctx.ast_mut() }));
    let result = transform(&mut ctx, default_plugin_options()).unwrap();
    let code = generate(&ctx, Default::default()).code;
    assert!(result.changed);
    assert!(code.contains("after()"));
    assert!(!code.contains("before()"));
}

#[test]
fn annotations() {
    let src = "function View(p) { return /* @__PURE__ */ <div>{p.x}</div>; }";
    let (result, code) = compile_source(src, default_plugin_options());
    assert!(result.changed);
    assert!(code.contains("/* @__PURE__ */ <div>"), "{code}");
}

#[test]
fn linting() {
    let a = Allocator::new();
    let src = "function View({flag}) { if (flag) useState(0); return <div />; }";
    let mut ctx = parse(&a, src);
    let before = generate(&ctx, Default::default()).code;
    let diagnostics = lint(&mut ctx, default_plugin_options()).unwrap();
    assert!(!diagnostics.is_empty());
    assert_eq!(generate(&ctx, Default::default()).code, before);

    let a = Allocator::new();
    let src = "function App({é, flag}) { if (flag) useState(0); return <div />; }";
    let mut ctx = parse(&a, src);
    let diagnostics = lint(&mut ctx, default_plugin_options()).unwrap();
    let loc = diagnostics[0].loc.as_ref().unwrap();
    assert_eq!(
        (loc.start.line, loc.start.column, loc.start.index),
        (1, 36, Some(37))
    );

    let src = "function App({flag}) {\rif (flag) useState(0); return <div />; }";
    let mut ctx = parse(&a, src);
    let diagnostics = lint(&mut ctx, default_plugin_options()).unwrap();
    let loc = diagnostics[0].loc.as_ref().unwrap();
    assert_eq!((loc.start.line, loc.start.column), (2, 10));
}

#[test]
fn ref_diagnostics() {
    let a = Allocator::new();
    let source = "import { useRef } from 'react';\nfunction App() { const ref = useRef(1); return ref.current; }";
    let mut ctx = parse(&a, source);
    let before = generate(&ctx, Default::default()).code;
    let result = transform(&mut ctx, default_plugin_options()).unwrap();
    assert!(!result.changed);
    assert!(result.diagnostics.is_empty());

    let diagnostics = lint(&mut ctx, default_plugin_options()).unwrap();
    let [diagnostic] = diagnostics.as_slice() else {
        panic!("expected one ref diagnostic")
    };
    assert_eq!(diagnostic.rule_id.as_deref(), Some("refs"));
    assert!(matches!(diagnostic.severity, diagnostics::Severity::Error));
    assert_eq!(generate(&ctx, Default::default()).code, before);
}

#[test]
fn eligibility() {
    let options = default_plugin_options();
    let candidate = |source| {
        let a = Allocator::new();
        let ctx = parse(&a, source);
        // SAFETY: the prefilter only inspects handles from this AST.
        prefilter(unsafe { ctx.ast() }, &options).is_some()
    };
    let src = "const Button = React.forwardRef((props, ref) => <button ref={ref} />);";
    assert!(candidate(src));

    let src = "const Button = React.forwardRef(() => React.createElement('button'));";
    assert!(!candidate(src));

    let src = "export function useValue() { return use3rdParty(); }";
    assert!(candidate(src));

    let src = "export function useValue() { return 1; }";
    assert!(!candidate(src));

    let src = "function lower() { 'use strict'; 'use memo if(featureFlag)'; return 1; }";
    assert!(candidate(src));

    let src = "function lower() { work(); 'use memo'; }";
    assert!(!candidate(src));
}

#[test]
fn hygiene() {
    let src = "const undefined = 2; export function View({x = 1}) { \"use memo\"; return x; }";
    let (result, _) = compile_source(src, default_plugin_options());
    assert!(!result.changed);

    let src = "import { useMemoCache } from './cache'; export function View() { return <p>{useMemoCache(1)}</p>; }";
    let (result, _) = compile_source(src, default_plugin_options());
    assert!(!result.changed);

    let src = "import { Infinity } from './icons'; export function View() { return <Infinity max={1 / 0} />; }";
    let (result, _) = compile_source(src, default_plugin_options());
    assert!(!result.changed);

    let src = "const NaN = 'invalid'; export function View() { return <p>{0 / 0}</p>; }";
    let (result, _) = compile_source(src, default_plugin_options());
    assert!(!result.changed);

    let src = "export function View({x}: any) { return <useMemoCache.Widget x={x} />; }";
    let (result, _) = compile_source(src, default_plugin_options());
    assert!(!result.changed);

    let src = "export function View(o: any) { \"use memo\"; return (0, o.label)?.(); }";
    let (result, _) = compile_source(src, default_plugin_options());
    assert!(!result.changed);
}

#[test]
fn preserve_chain_boundaries() {
    let src = "const pick = (v: any) => v?.profile!.name;\nexport const Card = () => <article />;";
    let (result, code) = compile_source(src, default_plugin_options());
    assert!(!result.changed);
    assert!(code.contains("v?.profile!.name"));

    let src = "const pick = (v: any) => v?.method<string>?.();\nexport const Card = () => <i />;";
    let (result, code) = compile_source(src, default_plugin_options());
    assert!(result.changed);
    assert!(code.contains("v?.method<string>?.()"));
}

#[test]
fn preserve_types() {
    let src = "const handlers = { click(this: HTMLElement) { return this; } };\nexport const Card = () => <article />;";
    let (result, code) = compile_source(src, default_plugin_options());
    assert!(result.changed);
    assert!(code.contains("click(this: HTMLElement)"), "{code}");

    let src = "export function App({ obj }: { obj: { a: number } }) {\n    const v: { a: number } = obj;\n    return <div>{v.a}</div>;\n}";
    let (result, code) = compile_source(src, default_plugin_options());
    assert!(result.changed);
    assert!(code.contains("const v: {"), "{code}");

    let src = r#"export function App({value}: {value: number}) { "use memo"; const unused: number = 0, used: string = String(value); return <div title={used}>{value}</div>; }"#;
    let (result, code) = compile_source(src, default_plugin_options());
    assert!(result.changed);
    assert!(!code.contains("unused"));
    assert!(code.contains("const used: string = String(value)"));

    let src = "function App({value}) { const unused: number = 0, used = String(value); return <div>{used}</div>; }";
    let (result, code) = compile_source(src, default_plugin_options());
    assert!(result.changed);
    assert!(code.contains("const used = String(value)"));

    let src = "function App({value}) { const a: number = value + 1, b: string = String(value); return <div title={b}>{a}</div>; }";
    let (result, code) = compile_source(src, default_plugin_options());
    assert!(result.changed);
    assert!(code.contains("const a: number"));
    assert!(code.contains("const b: string"));

    let src = "function App({value}) { let text: string; text = String(value); return <div>{text}</div>; }";
    let (result, code) = compile_source(src, default_plugin_options());
    assert!(result.changed);
    assert!(code.contains("let text: string;"));

    let src = "export function App() {\n    const out = tag<string>`plain`;\n    return <div>{out}</div>;\n}\nfunction tag<T>(s: TemplateStringsArray): T { return s.raw as any; }";
    let (result, code) = compile_source(src, default_plugin_options());
    assert!(result.changed);
    assert!(code.contains("tag<string>`plain`"), "{code}");
}

#[test]
fn preserve_jsx() {
    let src = "export function App() { return <div title=\"&amp;copy;\" />; }";
    let (result, code) = compile_source(src, default_plugin_options());
    assert!(result.changed);
    assert!(code.contains("title={\"&copy;\"}"), "{code}");

    let src = "export function App({ label }: { label: string }) {\n    return <pre>a\tb</pre>;\n}";
    let (result, code) = compile_source(src, default_plugin_options());
    assert!(result.changed);
    assert!(code.contains("a\tb"), "{code}");
}

fn round_trip_jsx_text(source: &str, parser: Options, edit: impl FnOnce(&mut String)) -> String {
    use react_compiler_ast::{expressions::Expression, jsx::JSXChild, statements::Statement};

    let arena = Allocator::new();
    let parsed = Parser::init(&arena, source, parser, NoTokenParserConfig).parse();
    assert!(parsed.diagnostics.is_empty());
    let mut ctx = parsed.ast;
    // SAFETY: both directions use handles from this context only.
    let mut bridge = convert::Context::new(unsafe { ctx.ast_mut() });
    let mut file = bridge.file().unwrap();
    let Statement::ExpressionStatement(stmt) = &mut file.program.body[0] else {
        panic!("expected expression")
    };
    let Expression::JSXElement(element) = &mut *stmt.expression else {
        panic!("expected JSX element")
    };
    match &mut element.children[0] {
        JSXChild::JSXText(text) => edit(&mut text.value),
        JSXChild::JSXExpressionContainer(container) => {
            let react_compiler_ast::jsx::JSXExpressionContainerExpr::Expression(expr) =
                &mut container.expression
            else {
                panic!("expected expression")
            };
            let Expression::StringLiteral(lit) = &mut **expr else {
                panic!("expected string literal")
            };
            let mut value = lit.value.to_string_lossy();
            edit(&mut value);
            lit.value = value.into();
        }
        _ => panic!("expected JSX text"),
    }
    bridge.replace(&file).unwrap();
    generate(&ctx, Default::default()).code
}

#[test]
fn jsx_text() {
    let raw = Options {
        lang: Lang::Jsx,
        ..Default::default()
    };
    let decoded = Options {
        decode_jsx_html_entities: true,
        ..raw
    };
    for parser in [raw, decoded] {
        let source = "<b>\r\n&amp;amp;&#32;\r\n</b>;";
        let code = round_trip_jsx_text(source, parser, |v| assert_eq!(v, "&amp; "));
        assert_eq!(code.trim_end(), source);
    }

    let code = round_trip_jsx_text("<b>before</b>;", raw, |v| *v = "<{&}>".into());
    assert_eq!(code.trim_end(), "<b>&lt;&#123;&amp;&#125;&gt;</b>;");
}

fn babel_file(source: &str) -> react_compiler_ast::File {
    let arena = Allocator::new();
    let mut ctx = parse(&arena, source);
    // SAFETY: the converter reads only handles belonging to this context.
    convert::Context::new(unsafe { ctx.ast_mut() })
        .file()
        .unwrap()
}

#[test]
fn babel_tags() {
    use react_compiler_ast::statements::Statement;

    let file = babel_file("type Names = Child<string>[];");
    let Statement::TSTypeAliasDeclaration(alias) = &file.program.body[0] else {
        panic!("expected type alias")
    };
    let ty = alias.type_annotation.parse_value();
    assert_eq!(ty["type"], "TSArrayType");
    assert_eq!(ty["elementType"]["type"], "TSTypeReference");
    assert_eq!(ty["elementType"]["typeName"]["type"], "Identifier");
    assert_eq!(
        ty["elementType"]["typeParameters"]["params"][0]["type"],
        "TSStringKeyword"
    );

    let file = babel_file("export import util = require('./util');");
    let Statement::Unknown(export) = &file.program.body[0] else {
        panic!("expected passthrough statement")
    };
    assert_eq!(export.node_type(), "TSImportEqualsDeclaration");
}

#[test]
fn conversion_failure() {
    use react_compiler_ast::{
        common::RawNode,
        statements::{Statement, UnknownStatement},
    };

    let arena = Allocator::new();
    let mut ctx = parse(&arena, "export const item = 1;");
    let before = generate(&ctx, Default::default()).code;
    let sizes = (ctx.node_count(), ctx.extra_data_count());
    // SAFETY: the converter and all handles refer to this context only.
    let mut bridge = convert::Context::new(unsafe { ctx.ast_mut() });
    let mut file = bridge.file().unwrap();
    let raw = RawNode::from_value(&serde_json::json!({"type":"UnknownDeclaration"}));
    file.program
        .body
        .push(Statement::Unknown(UnknownStatement::from_raw(raw).unwrap()));
    assert!(bridge.replace(&file).is_err());
    assert_eq!((ctx.node_count(), ctx.extra_data_count()), sizes);
    assert_eq!(generate(&ctx, Default::default()).code, before);
}
