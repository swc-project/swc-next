// Single-file cases from esbuild's scripts/verify-source-map.js.
// https://github.com/evanw/esbuild/blob/6ff1d8b0/scripts/verify-source-map.js
// Decode with an independent consumer and check positions computed from the source and output.
use sourcemap::{SourceMap as DecodedSourceMap, Token};
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::Lang;
use swc_next_ecma_codegen::{Options as GeneratorOptions, SourceMap, generate};
use swc_next_ecma_minifier::{MangleOptions, Minifier, MinifierOptions, PropertyMangleOptions};
use swc_next_ecma_parser::{CommentMode, NoTokenParserConfig, Options as ParseOptions, Parser};

const SOURCE_PATH: &str = "file name with spaces.js";

struct Config {
    generator: GeneratorOptions,
    mangle: Option<MangleOptions>,
    newline: &'static str,
}

fn configurations() -> impl Iterator<Item = Config> {
    // Match the upstream LF/CRLF and minify matrix.
    [false, true].into_iter().flat_map(|minify| {
        ["\n", "\r\n"].into_iter().map(move |newline| Config {
            generator: GeneratorOptions {
                minify,
                source_map_path: Some(SOURCE_PATH.into()),
                ..GeneratorOptions::default()
            },
            mangle: None,
            newline,
        })
    })
}

struct Output {
    source: String,
    code: String,
    map: DecodedSourceMap,
}

fn decode_map(map: &SourceMap<&str>, source: &str) -> DecodedSourceMap {
    DecodedSourceMap::from_slice(map.to_json_string(Some(source)).as_bytes()).unwrap()
}

#[track_caller]
fn generate_output(source: &str, lang: Lang, config: &Config) -> Output {
    let source = source.replace('\n', config.newline);
    let allocator = Allocator::new();
    let parse_options = ParseOptions {
        lang,
        comments: CommentMode::Flat,
        ..ParseOptions::default()
    };
    let mut parsed = Parser::init(&allocator, &source, parse_options, NoTokenParserConfig).parse();
    assert!(parsed.diagnostics.is_empty());
    if let Some(mangle) = &config.mangle {
        Minifier::minify(
            &mut parsed.ast,
            MinifierOptions {
                compress: None,
                mangle: Some(mangle.clone()),
            },
        );
    }
    let generated = generate(&parsed.ast, config.generator.clone());
    let map = decode_map(generated.map.as_ref().unwrap(), &source);
    assert_eq!(map.get_source_count(), 1);
    assert_eq!(map.get_source(0), Some(SOURCE_PATH));
    assert_eq!(map.get_source_contents(0), Some(source.as_str()));
    let code = generated.code;
    let output = Output { source, code, map };
    output.expect_coverage();
    output
}

fn position(text: &str, offset: usize) -> (u32, u32) {
    let mut line = 0;
    let mut column = 0;
    let mut chars = text[..offset].chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                line += 1;
                column = 0;
            }
            '\n' | '\u{2028}' | '\u{2029}' => {
                line += 1;
                column = 0;
            }
            _ => column += ch.len_utf16() as u32,
        }
    }
    (line, column)
}

impl Output {
    #[track_caller]
    fn expect_mapping(&self, original: &str, generated: &str) -> Token<'_> {
        let original = position(&self.source, self.source.find(original).unwrap());
        let generated = position(&self.code, self.code.find(generated).unwrap());
        let token = self.map.lookup_token(generated.0, generated.1).unwrap();
        assert_eq!(token.get_src(), original);
        assert_eq!(token.get_source(), Some(SOURCE_PATH));
        assert!(self.map.tokens().any(|token| {
            token.get_src_id() == 0 && token.get_src() == original && token.get_dst() == generated
        }));
        token
    }

    #[track_caller]
    fn expect_string(&self, value: &str) {
        let quoted = format!("\"{value}\"");
        let original = if self.source.contains(&quoted) {
            quoted.clone()
        } else {
            format!("'{value}'")
        };
        self.expect_mapping(&original, &quoted);
    }

    #[track_caller]
    fn expect_name(&self, name: &str) {
        let token = self.expect_mapping(name, name);
        // Like esbuild, accept omitted names when the printed spelling is unchanged.
        assert_eq!(token.get_name().unwrap_or(name), name);
    }

    #[track_caller]
    fn expect_renamed(&self, spelling: &str) {
        let name = spelling.trim_matches(['\'', '"']);
        assert!(self.source.contains(spelling));
        assert!(!self.code.contains(name));
        // A generated '(' can share a source position with the renamed parameter.
        // Round-trip each occurrence through the named segment, like esbuild's checkNames.
        let mut named = self.map.tokens().filter(|t| t.get_name() == Some(name));
        for (offset, _) in self.source.match_indices(spelling) {
            let (line, column) = named.next().expect("missing renamed token").get_dst();
            // The ASCII fixtures can use different short names as mangling evolves.
            let generated = self.code.lines().nth(line as usize).unwrap();
            let start = generated.as_bytes()[column as usize];
            if spelling == name {
                assert!(swc_next_ecma_ast::is_ident_start_ascii(start));
            } else {
                assert!(matches!(start, b'\'' | b'"'));
            }
            let token = self.map.lookup_token(line, column).unwrap();
            assert_eq!(token.get_src(), position(&self.source, offset));
            assert_eq!(token.get_name(), Some(name));
        }
        assert!(named.next().is_none());
    }

    #[track_caller]
    fn expect_coverage(&self) {
        for (line, text) in self.code.lines().enumerate() {
            let trimmed = text.trim_start();
            if trimmed.is_empty() || trimmed.starts_with("#!") || trimmed.starts_with("//") {
                continue;
            }
            let start_col = text[..text.len() - trimmed.len()].encode_utf16().count();
            for column in start_col..=text.encode_utf16().count() {
                let token = self.map.lookup_token(line as u32, column as u32).unwrap();
                assert_eq!(token.get_dst_line(), line as u32);
                assert!(token.has_source());
            }
        }
    }
}

#[test]
fn test_mappings() {
    let js = Lang::Js;
    for config in configurations() {
        // testCaseFileNameWithSpaces.
        let output = generate_output("console . log ( \"test\" )", js, &config);
        output.expect_string("test");

        // testCaseES6 and testCaseCommonJS.
        let output = generate_output("function a0() { a1(\"a0\") }", js, &config);
        output.expect_string("a0");

        let output = generate_output("export function b0() { b1(\"b0\") }", js, &config);
        output.expect_string("b0");

        let output = generate_output("exports.c0 = function() { c1(\"c0\") }", js, &config);
        output.expect_string("c0");

        let output = generate_output("function c2() { throw new Error(\"c2\") }", js, &config);
        output.expect_string("c2");
    }
}

#[test]
fn test_imports() {
    let js = Lang::Js;
    for config in configurations() {
        let output = generate_output("const mod = await import(\n  './mod.js'\n);", js, &config);
        output.expect_mapping(")", ")");

        // testCaseES6.
        let output = generate_output("import { b0 } from './b-dir/b'", js, &config);
        output.expect_string("./b-dir/b");
        output.expect_name("b0");

        // testCaseCommonJS.
        let output = generate_output("const { b0 } = require('./b-dir/b')", js, &config);
        output.expect_string("./b-dir/b");

        // testCaseDynamicImport.
        let output = generate_output("import(\"./ext/a.js\").then(then)", js, &config);
        output.expect_string("./ext/a.js");

        // testCaseEmptyFile.
        let output = generate_output("export { default as fn } from './test'", js, &config);
        output.expect_string("./test");

        let output = generate_output("import d\nfrom'x'with{\ntype:'json'\n}", js, &config);
        output.expect_name("d");
        output.expect_string("x");
        output.expect_mapping("import", "with");
        output.expect_name("type");
        output.expect_string("json");
    }
}

#[test]
fn test_unicode() {
    // testCaseUnicode.
    let js = Lang::Js;
    for config in configurations() {
        let output = generate_output("console.log('🍕🍕🍕', \"a\")", js, &config);
        output.expect_string("a");

        let output = generate_output("console.log({𐀀: \"b\"})", js, &config);
        output.expect_string("b");

        let output = generate_output("[\n'🍕',\n'last'\n]", js, &config);
        output.expect_string("🍕");
        output.expect_string("last");
        output.expect_mapping("]", "]");
    }
}

#[test]
fn test_comparisons() {
    for config in configurations() {
        let output = generate_output(
            r#"f(𠮷 < max, high > "a\"'" as boolean);"#,
            Lang::Ts,
            &config,
        );
        output.expect_name("𠮷");
        output.expect_name("max");
        output.expect_name("high");

        let output = generate_output("[(low < max), high > (limit ?? 0)];", Lang::Tsx, &config);
        output.expect_name("low");
        output.expect_name("limit");
        output.expect_mapping("]", "]");
    }
}

#[test]
fn test_names() {
    // testCaseNames, with the /**/ position markers removed.
    let js = Lang::Js;
    for config in configurations() {
        let output = generate_output("var foo = foo || 0", js, &config);
        output.expect_name("foo");

        let output = generate_output("function fn(bar) {}", js, &config);
        output.expect_name("fn");
        output.expect_name("bar");

        let output = generate_output("class cls {}", js, &config);
        output.expect_name("cls");

        let output = generate_output("export let foo = bar => bar()", js, &config);
        output.expect_name("foo");
        output.expect_name("bar");

        let output = generate_output("var { mangle_: bar } = foo", js, &config);
        output.expect_name("mangle_");
        output.expect_name("bar");

        let output = generate_output("var { 'mangle_': bar } = foo", js, &config);
        output.expect_string("mangle_");
        output.expect_name("bar");

        let output = generate_output("foo.mangle_ = 1", js, &config);
        output.expect_name("mangle_");

        let output = generate_output("foo['mangle_']", js, &config);
        output.expect_string("mangle_");

        let output = generate_output("foo = { mangle_: 0 }", js, &config);
        output.expect_name("mangle_");

        let output = generate_output("foo = { 'mangle_': 0 }", js, &config);
        output.expect_string("mangle_");

        let output = generate_output("foo = class { mangle_ = 0 }", js, &config);
        output.expect_name("mangle_");

        let output = generate_output("foo = class { 'mangle_' = 0 }", js, &config);
        output.expect_string("mangle_");

        let output = generate_output("foo = 'mangle_' in bar", js, &config);
        output.expect_string("mangle_");
    }
}

#[test]
fn test_mangled_names() {
    // testCaseNames with identifier mangling, --mangle-props and --mangle-quoted.
    let js = Lang::Js;
    let properties = |mangle_quoted| MangleOptions {
        props: Some(PropertyMangleOptions {
            regex: "^mangle_$".into(),
            mangle_quoted,
            ..PropertyMangleOptions::default()
        }),
        ..MangleOptions::default()
    };
    for mut config in configurations() {
        config.mangle = Some(MangleOptions {
            top_level: true,
            ..MangleOptions::default()
        });
        let output = generate_output("var foo = foo || 0", js, &config);
        output.expect_renamed("foo");

        let output = generate_output("function fn(bar) {}", js, &config);
        output.expect_renamed("fn");
        output.expect_renamed("bar");

        let output = generate_output("class cls {}", js, &config);
        output.expect_renamed("cls");

        let output = generate_output("export let foo = bar =>\nbar()", js, &config);
        output.expect_name("foo");
        output.expect_renamed("bar");

        config.mangle = Some(properties(false));
        let output = generate_output("var { mangle_: bar } = foo", js, &config);
        output.expect_renamed("mangle_");

        let output = generate_output("foo.mangle_ = 1", js, &config);
        output.expect_renamed("mangle_");

        let output = generate_output("foo = { mangle_: 0 }", js, &config);
        output.expect_renamed("mangle_");

        let output = generate_output("foo = class { mangle_ = 0 }", js, &config);
        output.expect_renamed("mangle_");

        let output = generate_output("foo['mangle_']", js, &config);
        output.expect_string("mangle_");
        assert_eq!(output.map.get_name_count(), 0);

        config.mangle = Some(properties(true));
        let output = generate_output("foo = 'mangle_'", js, &config);
        output.expect_string("mangle_");
        assert_eq!(output.map.get_name_count(), 0);

        let output = generate_output("var { 'mangle_': bar } = foo", js, &config);
        output.expect_renamed("'mangle_'");

        let output = generate_output("foo['mangle_']", js, &config);
        output.expect_renamed("'mangle_'");

        let output = generate_output("foo = { 'mangle_': 0 }", js, &config);
        output.expect_renamed("'mangle_'");

        let output = generate_output("foo = class { 'mangle_' = 0 }", js, &config);
        output.expect_renamed("'mangle_'");

        let output = generate_output("foo = 'mangle_' in bar", js, &config);
        output.expect_renamed("'mangle_'");

        let output = generate_output("foo[flag ? 'mangle_' : 'mangle_']", js, &config);
        output.expect_renamed("'mangle_'");

        let output = generate_output(r#"foo[(log(), "mangle_")]"#, js, &config);
        output.expect_renamed(r#""mangle_""#);
    }
}

#[test]
fn test_jsx() {
    // JSX expressions extracted from testCaseJSXRuntime.
    let jsx = Lang::Jsx;
    for config in configurations() {
        let output = generate_output("<Fragment id=\"A0\"><>a0</></Fragment>", jsx, &config);
        output.expect_string("A0");

        let output = generate_output("<div {...jsx} data-testid=\"A1\">a1</div>", jsx, &config);
        output.expect_string("A1");
    }
}
