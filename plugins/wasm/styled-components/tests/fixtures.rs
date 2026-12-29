use std::{fs, path::Path};

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{AstCtx, Lang, SourceType};
use swc_next_ecma_codegen::{Comments, Options as PrintOptions, generate};
use swc_next_ecma_parser::{NoTokenParserConfig, Options, Parser};
use swc_next_styled_components::transform;

fn parse<'a>(arena: &'a Allocator, source: &'a str) -> AstCtx<'a> {
    parse_with(
        arena,
        source,
        Options {
            lang: Lang::Jsx,
            preserve_parens: false,
            ..Default::default()
        },
    )
}

fn parse_with<'a>(arena: &'a Allocator, source: &'a str, options: Options) -> AstCtx<'a> {
    let parsed = Parser::init(arena, source, options, NoTokenParserConfig).parse();
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    parsed.ast
}

fn print(ast: &AstCtx) -> String {
    generate(
        ast,
        PrintOptions {
            comments: Comments::annotations(),
            ..Default::default()
        },
    )
    .code
}

fn canonical(source: &str) -> String {
    print(&parse(&Allocator::new(), source)).replace("/*#__PURE__*/", "/* #__PURE__ */")
}

#[test]
fn upstream() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut paths = fs::read_dir(root)
        .unwrap()
        .map(|p| p.unwrap().path())
        .collect::<Vec<_>>();
    paths.sort();
    for dir in paths {
        let path = dir.join("code.js");
        let input = fs::read_to_string(&path).unwrap();
        let config = fs::read_to_string(dir.join("config.json")).unwrap();
        let arena = Allocator::new();
        let mut ctx = parse(&arena, &input);
        transform(
            &mut ctx,
            path.to_str().unwrap(),
            &serde_json::from_str(&config).unwrap(),
        );
        let actual = canonical(&print(&ctx));
        let expected = canonical(&fs::read_to_string(dir.join("output.js")).unwrap());
        assert_eq!(actual, expected, "{}", dir.display());
    }
}

fn render(source: &str, options: Options, config: &str) -> String {
    let arena = Allocator::new();
    let mut ctx = parse_with(&arena, source, options);
    transform(
        &mut ctx,
        "ui/index.tsx",
        &serde_json::from_str(config).unwrap(),
    );
    print(&ctx)
}

#[test]
fn css_objects() {
    let jsx = Options {
        lang: Lang::Jsx,
        ..Default::default()
    };
    let output = render(
        "const p = 'red'; export function App({background}) { return <div css={{background, get color() { return p; }}} />; }",
        jsx,
        "{}",
    );
    assert!(output.contains("$_css={{"));
    assert!(output.find("return p;").unwrap() < output.find("var _StyledDiv").unwrap());

    let output = render(
        "export const App = () => <div css={{...shared}} title={update(shared)} />;",
        jsx,
        "{}",
    );
    assert!(output.find("...shared").unwrap() < output.find("update(shared)").unwrap());
}

#[test]
fn explicit_config() {
    let options = Options::default();
    let output = render(
        "import styled from 'styled-components'; const Box = styled.div.withConfig({'componentId': 'manual'})({});",
        options,
        "{}",
    );
    assert_eq!(output.matches("componentId").count(), 1);
    assert!(output.contains("\"manual\""));

    let output = render(
        "import styled from 'styled-components'; const Box = styled.div.withConfig({componentId}).attrs({})({});",
        options,
        "{}",
    );
    assert_eq!(output.matches("componentId").count(), 1);
    assert!(output.contains("ui__Box"));

    let output = render(
        "import styled from 'styled-components'; const Box = styled.div.withConfig({...ids, displayName: 'Box'})({});",
        options,
        "{}",
    );
    assert!(output.contains("...ids"));
    assert!(!output.contains("componentId"));
}

#[test]
fn bindings() {
    let tsx = Options {
        lang: Lang::Tsx,
        ..Default::default()
    };
    let output = render(
        "import styled from 'styled-components'; function local(styled: Styles) { return styled.div`color: red;`; }",
        tsx,
        "{}",
    );
    assert!(!output.contains("withConfig"));
    assert!(output.contains("styled.div`color: red;`"));

    let output = render(
        "import styled from 'styled-components'; const Box = styled.div<Props>`color: red;`;",
        tsx,
        r#"{"pure":true,"transpileTemplateLiterals":false}"#,
    );
    assert!(output.contains("/* #__PURE__ */ styled.div.withConfig("));
    assert!(output.contains("ui__Box"));
    assert!(output.contains("<Props>`color:red;`"));

    let output = render(
        "import * as sc from 'styled-components'; export const check = sc.isStyledComponent('div');",
        tsx,
        "{}",
    );
    assert!(output.contains("sc.isStyledComponent(\"div\")"));

    let output = render(
        "import * as sc from 'styled-components'; const Box = sc.styled.div`color: red;`;",
        tsx,
        "{}",
    );
    assert!(output.contains("sc.styled.div.withConfig("));

    let cjs = Options {
        lang: Lang::Jsx,
        source_type: SourceType::CommonJs,
        ..Default::default()
    };
    let output = render(
        "module.exports = () => <div css=\"color: red;\" />;",
        cjs,
        "{}",
    );
    assert!(output.contains("require(\"styled-components\").default"));
    assert!(output.contains("<_StyledDiv"));
}
