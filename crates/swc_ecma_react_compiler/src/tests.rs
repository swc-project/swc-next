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
fn components() {
    let (result, code) = compile_source(
        "export function View({name}: {name: string}) { return <div>{name}</div>; }",
        default_plugin_options(),
    );
    assert!(result.changed);
    assert!(code.contains("react/compiler-runtime"));
    assert!(code.contains("!=="));
    assert!(code.contains("name: string"));

    let (result, code) = compile_source(
        "export default interface Props { title: string }\nexport const Card = () => <article />;",
        default_plugin_options(),
    );
    assert!(result.changed);
    assert!(code.contains("export default interface Props"));
}
#[test]
fn skip() {
    let (result, _) = compile_source(
        "export function View() { 'use no memo'; return <div />; }",
        default_plugin_options(),
    );
    assert!(!result.changed);

    let (result, _) = compile_source(
        "function useResource() { using r = open(); return <div>{r.name}</div>; }",
        default_plugin_options(),
    );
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
    let mut ctx = parse(
        &a,
        "export function Card() { return <article>{before()}</article>; }",
    );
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
    let options = default_plugin_options();
    let (result, code) = compile_source(
        "function View(p) { return /* @__PURE__ */ <div>{p.x}</div>; }",
        options,
    );
    assert!(result.changed);
    assert!(code.contains("/* @__PURE__ */ <div>"), "{code}");
}

#[test]
fn linting() {
    let a = Allocator::new();
    let mut ctx = parse(
        &a,
        "function View({flag}) { if (flag) useState(0); return <div />; }",
    );
    let before = generate(&ctx, Default::default()).code;
    let diagnostics = lint(&mut ctx, default_plugin_options()).unwrap();
    assert!(!diagnostics.is_empty());
    assert_eq!(generate(&ctx, Default::default()).code, before);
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
    assert!(candidate(
        "const Button = React.forwardRef((props, ref) => <button ref={ref} />);"
    ));

    assert!(!candidate(
        "const Button = React.forwardRef(() => React.createElement('button'));"
    ));

    assert!(candidate(
        "export function useValue() { return use3rdParty(); }"
    ));

    assert!(!candidate("export function useValue() { return 1; }"));

    assert!(candidate(
        "function lower() { 'use strict'; 'use memo if(featureFlag)'; return 1; }"
    ));

    assert!(!candidate("function lower() { work(); 'use memo'; }"));
}

#[test]
fn preserve_chain_boundaries() {
    let src = "const pick = (v: any) => v?.profile!.name;\nexport const Card = () => <article />;";
    let (result, code) = compile_source(src, default_plugin_options());
    assert!(result.changed);
    assert!(code.contains("v?.profile!.name"));

    let src =
        "const pick = (v: any) => v?.method<string>?.();\nexport const Card = () => <article />;";
    let (result, code) = compile_source(src, default_plugin_options());
    assert!(result.changed);
    assert!(code.contains("v?.method<string>?.()"));
}

#[test]
fn preserve_method_this_param() {
    let src = "const handlers = { click(this: HTMLElement) { return this; } };\nexport const Card = () => <article />;";
    let (result, code) = compile_source(src, default_plugin_options());
    assert!(result.changed);
    assert!(code.contains("click(this: HTMLElement)"), "{code}");
}

#[test]
fn preserve_variable_declaration_type() {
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
}

#[test]
fn preserve_tagged_template_type_arguments() {
    let src = "export function App() {\n    const out = tag<string>`plain`;\n    return <div>{out}</div>;\n}\nfunction tag<T>(s: TemplateStringsArray): T { return s.raw as any; }";
    let (result, code) = compile_source(src, default_plugin_options());
    assert!(result.changed);
    assert!(code.contains("tag<string>`plain`"), "{code}");
}

#[test]
fn preserve_jsx_attribute_entities() {
    let a = Allocator::new();
    let mut ctx = parse(
        &a,
        "export function App() { return <div title=\"&amp;copy;\" />; }",
    );
    let result = transform(&mut ctx, default_plugin_options()).unwrap();
    assert!(result.changed);
    struct Find<'s, 'a> {
        ast: &'s Ast<'a>,
        value: Option<swc_next_ecma_ast::JsxAttributeValue>,
    }
    impl<'a> swc_next_ecma_ast::Visit<'a> for Find<'_, 'a> {
        fn ast(&self) -> &Ast<'a> {
            self.ast
        }
        fn visit_jsx_attribute(&mut self, node: swc_next_ecma_ast::JsxAttribute) {
            let name = node.name(self.ast).as_jsx_identifier(self.ast).unwrap();
            if self.ast.get_utf8(name.name(self.ast)) == "title" {
                self.value = node.value(self.ast);
            }
        }
    }
    let ast = unsafe { ctx.ast() };
    let mut find = Find { ast, value: None };
    swc_next_ecma_ast::VisitWith::visit_with(ast.root_program(), &mut find);
    let value = find.value.expect("missing title attribute");
    let swc_next_ecma_ast::JsxAttributeValueData::JsxExpressionContainer(container) =
        ast.jsx_attribute_value_data(value)
    else {
        panic!("expected expression container")
    };
    let swc_next_ecma_ast::JsxExpressionData::Expr(expr) =
        ast.jsx_expression_data(container.expression(ast))
    else {
        panic!("expected expression")
    };
    let swc_next_ecma_ast::ExprData::StringLiteral(lit) = ast.expr_data(expr) else {
        panic!("expected string literal expression")
    };
    assert_eq!(
        ast.get_wtf8(lit.value(ast)).as_str(),
        Some("&copy;"),
        "attribute entity should be decoded once"
    );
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
    let JSXChild::JSXText(text) = &mut element.children[0] else {
        panic!("expected JSX text")
    };
    edit(&mut text.value);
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
        let code = round_trip_jsx_text(source, parser, |v| assert_eq!(v, "\r\n&amp; \r\n"));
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
