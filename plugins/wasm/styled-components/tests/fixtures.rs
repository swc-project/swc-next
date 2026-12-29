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
        let config = serde_json::from_str(&config).unwrap();
        transform(&mut ctx, path.to_str().unwrap(), &config);
        let actual = canonical(&print(&ctx));
        let expected = canonical(&fs::read_to_string(dir.join("output.js")).unwrap());
        assert_eq!(actual, expected, "{}", dir.display());
    }
}

fn render(source: &str, options: Options, config: &str) -> String {
    let arena = Allocator::new();
    let mut ctx = parse_with(&arena, source, options);
    let config = serde_json::from_str(config).unwrap();
    transform(&mut ctx, "ui/index.tsx", &config);
    print(&ctx)
}

fn render_styled(source: &str, options: Options, config: &str) -> String {
    let source = format!("import styled from 'styled-components'; {source}");
    render(&source, options, config)
}

#[test]
fn css_comments() {
    let jsx = Options {
        lang: Lang::Jsx,
        ..Default::default()
    };
    let source = r#"styled.div`input[accept="image/*"] {display: none;} /* x */ color: red;`;"#;
    let output = render_styled(source, jsx, "{}");
    assert!(output.contains(r#"input[accept="image/*"]{display:none;}color:red;"#));

    let source = r#"styled.div`content: '/* text */'; /* remove */ color: red;`;"#;
    let output = render_styled(source, jsx, "{}");
    assert!(output.contains("content:'/* text */';color:red;"));

    let source = r#"styled.div`content: "a \\" /* keep */"; /* remove */ color: red;`;"#;
    let output = render_styled(source, jsx, "{}");
    assert!(output.contains("/* keep */"));
    assert!(!output.contains("/* remove */"));

    let source = r#"styled.div`[accept=\"image/*\"] { color: red; } /* remove */`;"#;
    let output = render_styled(source, jsx, "{}");
    assert!(output.contains("image/*"));
    assert!(output.contains("color:red;"));

    let source = "const App = () => <div css={`/* ${skip()} */color: ${read()};`} />;";
    let output = render(source, jsx, "{}");
    assert!(!output.contains("skip()"));
    assert!(output.contains("$_css={read()}"));

    let output = render(source, jsx, r#"{"minify":false}"#);
    assert!(output.contains("$_css={skip()}"));
    assert!(output.contains("$_css2={read()}"));

    let source = "const App = () => <div css={css`// ${skip()}\ncolor: red;`} />;";
    let output = render(source, jsx, "{}");
    assert!(!output.contains("skip()"));
    assert!(!output.contains("$_css"));

    let source = "styled.div`background: linear-gradient(\nred,\n // ${skip()},\nblue\n);`;";
    let output = render_styled(source, jsx, "{}");
    assert!(!output.contains("skip()"));
    assert!(!output.contains("//"));
    assert!(output.contains("blue"));

    let source = "styled.div`background: linear-gradient(\nred, // ${skip()}\nblue\n);`;";
    let output = render_styled(source, jsx, "{}");
    assert!(!output.contains("skip()"));
    assert!(!output.contains("//"));
    assert!(output.contains("blue"));

    let source = "styled.div`background: url(\n //cdn.example.com/icon.svg\n);`;";
    let output = render_styled(source, jsx, "{}");
    assert!(output.contains("//cdn.example.com/icon.svg"));
}

#[test]
fn pure_annotations() {
    let options = Options::default();
    let config = r#"{"pure":true}"#;
    let source = "import { useTheme as theme } from 'styled-components'; theme();";
    let output = render(source, options, config);
    assert!(!output.contains("#__PURE__"));

    let source = "const Box = styled(getComponent())`color: red;`;";
    let output = render_styled(source, options, config);
    assert!(!output.contains("#__PURE__"));

    let source = "const Box = styled.div.attrs(getAttrs()).withConfig({})({});";
    let output = render_styled(source, options, config);
    assert!(!output.contains("#__PURE__"));

    let source = "const Box = styled.div.withConfig({componentId: nextId()})``;";
    let output = render_styled(source, options, config);
    assert!(!output.contains("#__PURE__"));

    let source = "const Box = styled.div.attrs({role: 'button'})``;";
    let output = render_styled(source, options, config);
    assert!(output.contains("#__PURE__"));

    let source = "const sc = require('styled-components'); css(log());";
    let output = render(source, options, config);
    assert!(!output.contains("#__PURE__"));

    let source = "const sc = require('styled-components'); styled.div``;";
    let output = render(source, options, config);
    assert!(output.contains("withConfig"));
    assert!(!output.contains("#__PURE__"));

    let source = "const sc = require('styled-components'); sc.default.div``;";
    let output = render(source, options, config);
    assert!(output.contains("#__PURE__"));
}

#[test]
fn css_objects() {
    let jsx = Options {
        lang: Lang::Jsx,
        ..Default::default()
    };
    let source = "const p='red'; const App = x => <div css={{x, get color(){return p}}} />;";
    let output = render(source, jsx, "{}");
    assert!(output.contains("$_css={{"));
    assert!(output.find("return p;").unwrap() < output.find("var _StyledDiv").unwrap());

    let source = "export const App = () => <div css={{...shared}} title={update(shared)} />;";
    let output = render(source, jsx, "{}");
    assert!(output.find("...shared").unwrap() < output.find("update(shared)").unwrap());

    let source = "const App = () => <div css={{[propName]: 'red'}} title={after()} />;";
    let output = render(source, jsx, "{}");
    assert!(output.find("[propName]").unwrap() < output.find("after()").unwrap());
}

#[test]
fn explicit_config() {
    let options = Options::default();
    let source = "const Box = styled.div.withConfig({'componentId': 'manual'})({});";
    let output = render_styled(source, options, "{}");
    assert_eq!(output.matches("componentId").count(), 1);
    assert!(output.contains("\"manual\""));

    let source = "const Box = styled.div.withConfig({componentId}).attrs({})({});";
    let output = render_styled(source, options, "{}");
    assert_eq!(output.matches("componentId").count(), 1);
    assert!(output.contains("ui__Box"));

    let source = "const Box = styled.div.withConfig({...ids, displayName: 'Box'})({});";
    let output = render_styled(source, options, "{}");
    assert!(output.contains("...ids"));
    assert!(!output.contains("componentId"));

    let source = "const Box = (styled.div.withConfig(opts)).attrs({})({});";
    let output = render_styled(source, options, "{}");
    assert_eq!(output.matches("withConfig").count(), 1);
    assert!(!output.contains("componentId"));

    let source = "const Box = styled.div.withConfig(opts).withConfig({})`color: red;`;";
    let output = render_styled(source, options, "{}");
    assert!(!output.contains("displayName"));
    assert!(!output.contains("componentId"));
}

#[test]
fn bindings() {
    let tsx = Options {
        lang: Lang::Tsx,
        ..Default::default()
    };
    let source = "function local(styled: Styles) { return styled.div`color: red;`; }";
    let output = render_styled(source, tsx, "{}");
    assert!(!output.contains("withConfig"));
    assert!(output.contains("styled.div`color: red;`"));

    let config = r#"{"pure":true,"transpileTemplateLiterals":false}"#;
    let source = "const Box = styled.div<Props>`color: red;`;";
    let output = render_styled(source, tsx, config);
    assert!(output.contains("/* #__PURE__ */ styled.div.withConfig("));
    assert!(output.contains("ui__Box"));
    assert!(output.contains("<Props>`color:red;`"));

    let source = "const name = styled?.div({color: 'red'}).displayName;";
    let output = render_styled(source, tsx, config);
    assert!(output.contains("name = styled?.div.withConfig("));
    assert!(!output.contains("#__PURE__"));

    let source = "const name = styled.div?.({}).displayName;";
    let output = render_styled(source, tsx, config);
    assert!(output.contains("styled.div?.({}).displayName"));

    let source = "import * as sc from 'styled-components'; sc.isStyledComponent('div');";
    let output = render(source, tsx, "{}");
    assert!(output.contains("sc.isStyledComponent(\"div\")"));

    let source = "import * as sc from 'styled-components'; const Box = sc.styled.div`color: red;`;";
    let output = render(source, tsx, "{}");
    assert!(output.contains("sc.styled.div.withConfig("));

    let cjs = Options {
        lang: Lang::Jsx,
        source_type: SourceType::CommonJs,
        ..Default::default()
    };
    let source = "module.exports = () => <div css=\"color: red;\" />;";
    let output = render(source, cjs, "{}");
    assert!(output.contains("require(\"styled-components\").default"));
    assert!(output.contains("<_StyledDiv"));

    let source = "const B = require('./B'); const sc = require('styled-components');";
    let input = format!("{source} module.exports = () => <B css=\"color:red\" />;");
    let output = render(&input, cjs, "{}");
    assert!(output.find("const sc").unwrap() < output.find("sc.default(B)").unwrap());
    assert!(output.find("sc.default(B)").unwrap() < output.find("module.exports").unwrap());

    let source = "export const sc = require('styled-components'); const B = require('./B');";
    let input = format!("{source} export const view = <B css=\"color:red\" />;");
    let output = render(&input, tsx, "{}");
    assert!(output.find("sc.default(B)").unwrap() < output.find("export const view").unwrap());
}
