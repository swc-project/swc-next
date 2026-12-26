use sourcemap::SourceMap;
use swc_next::{
    BoolOr,
    js::{
        JsTransformApiOptions,
        generator::JsGeneratorConfig,
        transformer::{JsTransformerConfig, JsxConfig, transform_js_v1},
    },
};

struct Output {
    code: String,
    map: SourceMap,
}

impl Output {
    #[track_caller]
    fn original_position(&self, needle: &str) -> (u32, u32) {
        let prefix = &self.code[..self.code.find(needle).unwrap()];
        let line = prefix.bytes().filter(|&b| b == b'\n').count() as u32;
        let column = prefix.rsplit('\n').next().unwrap().encode_utf16().count() as u32;
        let token = self.map.lookup_token(line, column).unwrap();
        assert_eq!(token.get_dst_line(), line);
        assert!(token.has_source());
        token.get_src()
    }
}

#[track_caller]
fn transform_jsx(source: &str, jsx: &JsxConfig, minify: bool) -> Output {
    let options = JsTransformApiOptions {
        filename: Some("input.tsx".into()),
        source_map: Some(true),
        transformer: Some(JsTransformerConfig {
            jsx: Some(BoolOr::Options(jsx.clone())),
            ..Default::default()
        }),
        generator: Some(JsGeneratorConfig {
            minify: Some(minify),
            ..Default::default()
        }),
        ..Default::default()
    };
    let output = transform_js_v1(source, options);
    assert!(output.diagnostics.is_empty());
    assert_eq!(output.code.contains("__PURE__"), jsx.pure.unwrap_or(true));
    let map = output.map.unwrap();
    assert!(map.names.is_empty());
    Output {
        code: output.code,
        map: SourceMap::from_slice(map.to_json_string(None).as_bytes()).unwrap(),
    }
}

#[test]
fn jsx_runtime_calls() {
    let source = "<>\n  <A title=\"你好，世界 🌍\" />\n  <B />\n</>";
    for pure in [true, false] {
        let automatic = JsxConfig {
            pure: Some(pure),
            ..Default::default()
        };
        let development = JsxConfig {
            development: Some(true),
            ..automatic.clone()
        };

        for minify in [false, true] {
            let output = transform_jsx(source, &automatic, minify);
            assert_eq!(output.original_position("_jsxs("), (0, 0));
            assert_eq!(output.original_position("_jsx(A"), (1, 2));
            assert_eq!(output.original_position("_jsx(B"), (2, 2));

            let output = transform_jsx(source, &development, minify);
            assert_eq!(output.original_position("_jsxDEV(_Fragment"), (0, 0));
            assert_eq!(output.original_position("_jsxDEV(A"), (1, 2));
            assert_eq!(output.original_position("_jsxDEV(B"), (2, 2));

            let output = transform_jsx("const v = <A {...props} key={k} />", &automatic, minify);
            assert_eq!(output.original_position("_createElement("), (0, 10));
        }
    }
}
