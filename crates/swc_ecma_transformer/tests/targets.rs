mod support;

use serde_json::{Value, json};
use swc_next::js::{
    JsOutput, JsTransformApiOptions,
    transformer::checks::{check_output, transform_js_v2},
};
use swc_next_allocator::Allocator;
use swc_next_ecma_parser::{NoTokenParserConfig, Options, Parser};
use swc_next_ecma_transformer::{Feature, FeatureSet, Transformer, TransformerOptions};

fn transform(source: &str, config: Value) -> JsOutput {
    let options = serde_json::from_value(json!({"transformer": config})).unwrap();
    transform_js_v2(source, options).unwrap()
}

fn catch(config: Value) -> String {
    let output = transform("try { run() } catch { recover() }", config);
    assert!(output.diagnostics.is_empty());
    output.code
}

#[test]
fn target_support() {
    let es2018 = FeatureSet::from_edition(2018).unwrap();
    assert!(!es2018.contains(Feature::OptionalCatchBinding));
    assert!(es2018.contains(Feature::ObjectRestSpread));

    let es2019 = FeatureSet::from_edition(2019).unwrap();
    assert!(es2019.contains(Feature::OptionalCatchBinding));
    assert!(!es2019.contains(Feature::OptionalChaining));

    let chrome = FeatureSet::from_engines([("chrome", "66")]).unwrap();
    assert!(chrome.contains(Feature::OptionalCatchBinding));
    assert!(chrome.contains(Feature::NamedCapturingGroupsRegex));
    assert!(!chrome.contains(Feature::UnicodeGroupNamesRegex));

    let chrome = FeatureSet::from_engines([("chrome", "98")]).unwrap();
    assert!(chrome.contains(Feature::UnicodeGroupNamesRegex));

    let mixed = FeatureSet::from_engines([("chrome", "66"), ("node", "9.10")]).unwrap();
    assert!(!mixed.contains(Feature::OptionalCatchBinding));

    let unknown = FeatureSet::from_engines([("ie", "11")]).unwrap();
    assert_eq!(unknown, FeatureSet::empty());

    let node = FeatureSet::from_engines([("node", "25")]).unwrap();
    assert!(node.contains(Feature::ExplicitResourceManagement));

    let mixed = FeatureSet::from_engines([("node", "25"), ("chrome", "140")]).unwrap();
    assert!(!mixed.contains(Feature::ExplicitResourceManagement));

    let mut options = TransformerOptions::default();
    options.features.set(Feature::OptionalCatchBinding, true);
    assert!(options.should_lower(Feature::OptionalCatchBinding));
    assert_eq!(options.supported, FeatureSet::all());

    options.features.set(Feature::OptionalCatchBinding, false);
    assert!(!options.should_lower(Feature::OptionalCatchBinding));
}

// The public switches are coarser than the capabilities used for dispatch.
// Keep the public spellings independent of the bridge implementation.
fn feature_switch(feature: Feature) -> Option<&'static str> {
    use Feature::*;
    Some(match feature {
        Exponentiation => "exponentiation-operator",
        AsyncFunctions => "async-to-generator",
        AsyncGenerators => "async-generator-functions",
        ObjectRestSpread => "object-rest-spread",
        OptionalCatchBinding => "optional-catch-binding",
        JsonStrings => "json-strings",
        ExportNamespaceFrom => "export-namespace-from",
        NullishCoalescing => "nullish-coalescing-operator",
        OptionalChaining => "optional-chaining",
        LogicalAssignment => "logical-assignment-operators",
        ClassFields | PrivateMethods => "class-properties",
        StaticBlocks => "class-static-block",
        PrivateInObject => "private-property-in-object",
        NumericSeparator => "numeric-separator",
        BigInt => "bigint",
        NestedRestBinding => "nested-rest-binding",
        TemplateLiteralRevision => "template-literal-revision",
        ExplicitResourceManagement => "explicit-resource-management",
        DotAllRegex => "dotall-regex",
        StickyRegex => "sticky-regex",
        UnicodeRegex => "unicode-regex",
        UnicodeSetsRegex => "unicode-sets-regex",
        NamedCapturingGroupsRegex => "named-capturing-groups-regex",
        UnicodeGroupNamesRegex => "unicode-group-names-regex",
        DuplicateNamedCapturingGroupsRegex => "duplicate-named-capturing-groups-regex",
        UnicodePropertyRegex => "unicode-property-regex",
        RegexpModifiers => "regexp-modifiers",
        HasIndicesRegex | LookbehindAssertion => return None,
    })
}

fn check_target(name: &str, feature: Feature, input: &str, syntax: &str, native: bool) {
    // Prove the check can catch a missed rewrite even for features without
    // a public override. Only the selected feature may reject this input.
    if name == "esnext" {
        let mut options = TransformerOptions::default();
        swc_next_ecma_transformer::check_output(input, Options::default(), &options).unwrap();
        options.features.set(feature, true);
        assert!(
            swc_next_ecma_transformer::check_output(input, Options::default(), &options).is_err(),
            "{feature:?}"
        );
    }
    let preserves = |config: Value| {
        let output = transform(input, config);
        assert!(output.diagnostics.is_empty(), "{name} {input}");
        output.code.contains(syntax)
    };
    let mut config = json!({"target": name});
    assert_eq!(preserves(config.clone()), native, "{name} {input}");

    let Some(key) = feature_switch(feature) else {
        return;
    };
    // A lowered field also removes its brand checks. Leave the field
    // native to observe the private-in switch in isolation.
    if feature == Feature::PrivateInObject {
        config["features"]["class-properties"] = json!(false);
    }
    // Keep named captures native when exercising their more recent extensions.
    if matches!(
        feature,
        Feature::UnicodeGroupNamesRegex | Feature::DuplicateNamedCapturingGroupsRegex
    ) {
        config["features"]["named-capturing-groups-regex"] = json!(false);
    }
    config["features"][key] = json!(true);
    assert!(!preserves(config.clone()), "{name} {key}");

    config["features"][key] = json!(false);
    assert!(preserves(config), "{name} {key}");
}

#[test]
fn edition_presets() {
    use Feature::*;

    for (name, year) in support::presets() {
        let supported = FeatureSet::from_query(&name).unwrap();
        let expected = year.map_or_else(FeatureSet::all, |y| FeatureSet::from_edition(y).unwrap());
        assert_eq!(supported, expected);

        let mut covered = FeatureSet::empty();
        let mut check = |feature, since, input: &str, syntax: &str| {
            let native = year.is_none_or(|year| year >= since);
            assert_eq!(supported.contains(feature), native, "{name} {feature:?}");
            check_target(&name, feature, input, syntax, native);
            covered.insert(feature);
        };

        check(StickyRegex, 2015, "/a/y", "/a/y");
        check(UnicodeRegex, 2015, "/a/u", "/a/u");

        check(Exponentiation, 2016, "x ** y", "**");
        check(NestedRestBinding, 2016, "const [...[x]] = xs", "...[");

        check(
            AsyncFunctions,
            2017,
            "async function f() {}",
            "async function",
        );

        check(
            AsyncGenerators,
            2018,
            "async function* f() {}",
            "async function*",
        );
        check(ObjectRestSpread, 2018, "const o = { ...xs }", "...xs");
        check(TemplateLiteralRevision, 2018, r"tag`\unicode`", "tag`");
        check(DotAllRegex, 2018, "/./s", "/./s");
        check(LookbehindAssertion, 2018, "/(?<=a)b/", "/(?<=");
        check(NamedCapturingGroupsRegex, 2018, "/(?<x>a)/", "/(?<x>");
        check(UnicodePropertyRegex, 2018, r"/\p{L}/u", r"/\p{L}/u");

        check(OptionalCatchBinding, 2019, "try {} catch {}", "catch {");
        check(JsonStrings, 2019, "\"a\u{2028}b\";", "\u{2028}");

        check(
            ExportNamespaceFrom,
            2020,
            "export * as ns from 'lib'",
            "export * as",
        );
        check(NullishCoalescing, 2020, "x ?? y", "??");
        check(OptionalChaining, 2020, "x?.y", "?.");
        check(BigInt, 2020, "const n = 123n", "123n");
        check(UnicodeGroupNamesRegex, 2020, r"/(?<\u{78}>x)/", "/(?<");

        check(LogicalAssignment, 2021, "x ??= y", "??=");
        check(NumericSeparator, 2021, "const n = 1_000", "1_000");

        check(ClassFields, 2022, "class C { x = 1 }", "x = 1");
        check(PrivateMethods, 2022, "class C { #m() {} }", "#m()");
        check(StaticBlocks, 2022, "class C { static {} }", "static {");
        check(
            PrivateInObject,
            2022,
            "class C { #x; has(o) { return #x in o } }",
            "#x in",
        );
        check(HasIndicesRegex, 2022, "/x/d", "/x/d");

        check(UnicodeSetsRegex, 2024, "/[a&&b]/v", "/[a&&b]/v");

        check(
            DuplicateNamedCapturingGroupsRegex,
            2025,
            "/(?<x>a)|(?<x>b)/",
            "/(?<x>",
        );
        check(RegexpModifiers, 2025, "/(?i:x)/", "/(?i:");

        check(
            ExplicitResourceManagement,
            2027,
            "function f() { using file = open(); }",
            "using file",
        );

        assert_eq!(covered, FeatureSet::all());
    }
}

fn accepts_output(code: &str, options: &JsTransformApiOptions) -> bool {
    let output = JsOutput {
        code: code.into(),
        ..Default::default()
    };
    check_output(&output, options.clone()).is_ok()
}

#[test]
fn composed_checks() {
    let options = json!({"target":"es2019","decorators":true,"module":"commonjs"});
    let combined =
        serde_json::from_value(json!({"filename":"input.tsx","transformer":options})).unwrap();
    assert!(!accepts_output("x ??= y", &combined));
    assert!(!accepts_output("x ?? (x = y)", &combined));
    assert!(accepts_output("x != null ? x : (x = y)", &combined));

    assert!(!accepts_output("const x: number = 1", &combined));
    assert!(!accepts_output("const x = <View />", &combined));
    assert!(!accepts_output("@dec class C {}", &combined));
    assert!(!accepts_output("class C { accessor x }", &combined));
    assert!(!accepts_output("export default class C {}", &combined));
    assert!(accepts_output("class C { method() {} }", &combined));

    let options = json!({"target":"es2020","typescript":false,"jsx":{"preserve":true}});
    let preserved =
        serde_json::from_value(json!({"filename":"input.tsx","transformer":options})).unwrap();
    assert!(accepts_output("x ?? (x = y)", &preserved));
    assert!(accepts_output("const x: View = <View />", &preserved));
    assert!(accepts_output("class C { accessor x }", &preserved));

    let entry = json!({"mode":"entry-global","coreJs":"3.38","target":{"chrome":"65"}});
    let options = serde_json::from_value(json!({"transformer":{"polyfill":entry}})).unwrap();
    assert!(!accepts_output("import 'core-js/es/promise'", &options));
    assert!(accepts_output(
        "import 'core-js/modules/es.promise.js'",
        &options
    ));
}

#[test]
fn optional_catch_binding() {
    let lowered = catch(json!({"target": "es2018"}));
    assert!(lowered.contains("catch (_unused)"));

    let preserved = catch(json!({"target": "es2019"}));
    assert!(preserved.contains("catch {"));

    assert_eq!(catch(json!({})), preserved);
    assert_eq!(catch(json!({"target": "esnext"})), preserved);
    assert_eq!(catch(json!({"target": {"chrome": "65"}})), lowered);
    assert_eq!(catch(json!({"target": {"chrome": "66"}})), preserved);
    assert_eq!(
        catch(json!({"target": {"chrome": "66", "node": "9"}})),
        lowered
    );
    assert_eq!(catch(json!({"target": "chrome 65"})), lowered);
    assert_eq!(catch(json!({"target": ["chrome 66"]})), preserved);
    assert_eq!(
        catch(json!({"target": ["chrome 65", "chrome 66"]})),
        lowered
    );

    let force = json!({"target": "esnext", "features": {"optional-catch-binding": true}});
    assert_eq!(catch(force.clone()), lowered);

    let disable = json!({"target": "es2015", "features": {"optional-catch-binding": false}});
    assert_eq!(catch(disable), preserved);

    let output = transform("let _unused = 1; try {} catch { use(_unused) }", force);
    assert!(output.code.contains("catch (_unused2)"));
    assert!(output.code.contains("use(_unused)"));
}

#[test]
fn directive_strings() {
    let options = json!({"target": "es2018"});
    let source = "function f() { 'x\\\u{2028}y\\\\\u{2029}z' }";
    let output = transform(source, options.clone());
    assert!(output.code.contains("'x\\\u{2028}y\\\\\\u2029z'"));

    let source = "\"\\x61\u{2028}\u{2029}\"; use(value);";
    let output = transform(source, options);
    assert!(output.code.starts_with(r#""\x61\u2028\u2029";"#));
}

#[test]
fn define() {
    // This replacement deliberately exceeds the target. Check the public
    // transform directly since the output checks cover the entire file.
    let config = json!({"transformer": {"target": "es2018", "define": {
        "handler": "() => { 'a\u{2029}b'; return other?.size ?? 1_000 }",
        "other": "false"
    }}});
    let options = serde_json::from_value(config).unwrap();
    let output = swc_next::js::transformer::transform_js_v2("data?.send(handler())", options);
    assert!(output.diagnostics.is_empty());
    assert!(!output.code.contains("data?."));
    assert!(output.code.contains("'a\u{2029}b'"));
    assert!(output.code.contains("other?.size ?? 1_000"));
}

#[test]
fn invalid_targets() {
    let older = transform("", json!({"target": "es2014"}));
    assert!(!older.diagnostics.is_empty());

    let newer = transform("", json!({"target": "es2027"}));
    assert!(!newer.diagnostics.is_empty());

    let edition = transform("", json!({"target": "es5"}));
    assert!(!edition.diagnostics.is_empty());

    let engine = transform("", json!({"target": {"unknown": "10"}}));
    assert!(!engine.diagnostics.is_empty());

    let version = transform("", json!({"target": {"chrome": "12.x"}}));
    assert!(!version.diagnostics.is_empty());

    let empty = transform("", json!({"target": {}}));
    assert!(!empty.diagnostics.is_empty());

    let query = transform("", json!({"target": "broken query"}));
    assert!(!query.diagnostics.is_empty());
}

fn needs_transform(source: &str, options: &TransformerOptions) -> bool {
    let allocator = Allocator::default();
    let mut input =
        Parser::init(&allocator, source, Options::default(), NoTokenParserConfig).parse();
    assert!(input.diagnostics.is_empty());
    Transformer::prepare(&mut input.ast, options).is_some()
}

#[test]
fn sequences() {
    let output = transform("call(((a, b), (c, d)), e)", json!({}));
    assert!(output.code.contains("call((a, b, c, d), e)"));

    let es2018 = json!({"target": "es2018"});
    let output = transform("call(obj?.x, (a, /*keep*/ (b, c)), d)", es2018);
    assert!(output.code.contains("(a, /*keep*/ b, c), d"));
}

#[test]
fn retained_types() {
    let config =
        json!({"filename": "input.ts", "transformer": {"typescript": false, "target": "es2018"}});
    let options: JsTransformApiOptions = serde_json::from_value(config).unwrap();

    let input = "type T = | ((A | B) & (C & D))";
    let output = transform_js_v2(input, options.clone()).unwrap();
    assert!(output.code.contains(input));

    let input = "const size = data?.size as (1_000 | (2_000 | 3_000))";
    let output = transform_js_v2(input, options).unwrap();
    assert!(!output.code.contains("?."));
    assert!(output.code.contains("as (1000 | (2000 | 3000))"));
}

#[test]
fn skip_lowering() {
    let es2015 = TransformerOptions {
        supported: FeatureSet::from_edition(2015).unwrap(),
        ..Default::default()
    };
    assert!(!needs_transform("class C { method() {} }", &es2015));
    assert!(needs_transform("class C { field }", &es2015));
    assert!(needs_transform("class C { #method() {} }", &es2015));
    assert!(needs_transform("class C { static {} }", &es2015));

    assert!(!needs_transform("call(...args)", &es2015));
    assert!(!needs_transform(r"tag`\n`", &es2015));
    assert!(needs_transform(r"tag`\unicode`", &es2015));
    assert!(!needs_transform("const n = 1000", &es2015));
    assert!(!needs_transform("const n = 1_000", &es2015));
    assert!(!needs_transform("function f() { 'a\u{2028}b' }", &es2015));
    assert!(needs_transform("const n = 1_000n", &es2015));
    assert!(needs_transform("const n = value ?? 1_000", &es2015));
    assert!(!needs_transform("const xs = [...values]", &es2015));
    assert!(!needs_transform("const [x, ...xs] = values", &es2015));
    assert!(!needs_transform("function f(...args) {}", &es2015));
    assert!(needs_transform("const [...[x]] = values", &es2015));
    assert!(needs_transform("function f(...{length}) {}", &es2015));
    assert!(needs_transform("const obj = { ...values }", &es2015));
    assert!(needs_transform("const { ...rest } = obj", &es2015));

    let mut brands = TransformerOptions::default();
    brands.features.set(Feature::PrivateInObject, true);
    assert!(!needs_transform("class C { #x }", &brands));
    let check = "class C { #x; has(o) { return #x in o } }";
    assert!(needs_transform(check, &brands));

    let decorated = TransformerOptions {
        decorators: Some(Default::default()),
        ..Default::default()
    };
    assert!(!needs_transform("class C { field }", &decorated));
    assert!(needs_transform("@dec class C {}", &decorated));
    assert!(needs_transform("class C { @dec method() {} }", &decorated));
    assert!(needs_transform("class C { accessor x }", &decorated));

    let es2018 = TransformerOptions {
        supported: FeatureSet::from_edition(2018).unwrap(),
        ..Default::default()
    };
    assert!(!needs_transform("try {} catch (err) {}", &es2018));
    assert!(needs_transform("try {} catch {}", &es2018));
    assert!(needs_transform(
        "try {} catch (err) { log(err?.id) }",
        &es2018
    ));
    assert!(!needs_transform(
        "try {} catch {}",
        &TransformerOptions::default()
    ));

    assert!(!needs_transform("const re = /plain/g", &es2018));
    assert!(!needs_transform("const re = /(?:a)(?=b)(?!c)/", &es2015));
    assert!(!needs_transform(r"const re = /\w+/u", &es2015));
    assert!(!needs_transform("const re = /(?<name>x)/", &es2018));
    assert!(needs_transform("const re = /(?<=a)b/", &es2015));
    assert!(needs_transform(r"const re = /\p{Letter}/u", &es2015));
    assert!(!needs_transform("const re = /dot/s", &es2018));
    assert!(needs_transform("const re = /index/d", &es2018));

    let es2020 = TransformerOptions {
        supported: FeatureSet::from_edition(2020).unwrap(),
        ..Default::default()
    };
    assert!(!needs_transform("const n = 1_000n", &es2020));

    let source = "let same = 1_000; let same;";
    let options = json!({"parser": {"semanticErrors": true}, "transformer": {"target": "es2015"}});
    let options = serde_json::from_value(options).unwrap();
    let result = transform_js_v2(source, options).unwrap();
    assert!(!result.diagnostics.is_empty());
}

#[test]
fn asynchronous_modules() {
    let input = "export const value = await load()";
    let esm = transform(input, json!({"module":"preserve"}));
    assert!(esm.diagnostics.is_empty());
    assert!(esm.code.contains("await load()"));

    for format in ["commonjs", "amd", "umd"] {
        let options = json!({"module":format, "target":"es2015"});
        let output = transform(input, options.clone());
        assert_eq!(output.diagnostics.len(), 1);
        assert!(output.code.contains("export "));
        assert!(!output.code.contains("exports"));

        let output = transform(
            "export {}; for await (const x of items) { visit(x) }",
            options.clone(),
        );
        assert_eq!(output.diagnostics.len(), 1);
        assert!(output.code.contains("export "));
        assert!(!output.code.contains("exports"));

        let output = transform("export {}; await using file = open()", options.clone());
        assert_eq!(output.diagnostics.len(), 1);
        assert!(!output.code.contains("exports"));

        let output = transform("export const f = async () => await load()", options);
        assert!(output.diagnostics.is_empty());
        assert!(!output.code.contains("await "));
    }
}

#[test]
fn assumptions() {
    use swc_next_ecma_transformer::Assumptions;

    assert_eq!(Assumptions::default(), Assumptions::NO_NEW_ARROWS);
    assert_ne!(Assumptions::empty(), Assumptions::default());

    let mut loose = Assumptions::loose();
    assert!(loose.contains(Assumptions::default()));
    assert!(loose.contains(Assumptions::NO_DOCUMENT_ALL | Assumptions::SET_PUBLIC_CLASS_FIELDS));
    assert!(loose.contains(Assumptions::PRIVATE_FIELDS_AS_PROPERTIES));
    assert!(!loose.intersects(
        Assumptions::PRIVATE_FIELDS_AS_SYMBOLS
            | Assumptions::CONSTANT_SUPER
            | Assumptions::ITERABLE_IS_ARRAY
    ));

    let all = Assumptions::all();
    assert!(all.contains(loose | Assumptions::PRIVATE_FIELDS_AS_SYMBOLS));
    assert_eq!(all.bits().count_ones(), 26);
    loose.set(Assumptions::NO_DOCUMENT_ALL, false);
    assert!(!loose.contains(Assumptions::NO_DOCUMENT_ALL));
    assert!(loose.contains(Assumptions::SET_SPREAD_PROPERTIES));

    let input = "const options = { ...source, value: read() ?? 0 }";
    let normal = transform(input, json!({"target": "es2017"}));
    assert!(normal.code.contains("void 0"));
    assert!(!normal.code.contains("Object.assign("));

    let explicit = json!({"target": "es2017", "assumptions": {"noDocumentAll": false}});
    assert_eq!(transform(input, explicit).code, normal.code);

    let enabled = json!({"target": "es2017", "assumptions": {"setSpreadProperties": true, "noDocumentAll": true}});
    let output = transform(input, enabled);
    assert!(output.code.contains(" != null"));
    assert!(output.code.contains("Object.assign("));

    let custom = json!({"target": "es2017", "assumptions": {"setSpreadProperties": true, "noDocumentAll": false}});
    let output = transform(input, custom);
    assert!(output.code.contains("void 0"));
    assert!(output.code.contains("Object.assign("));

    let native = json!({"assumptions": {"setSpreadProperties": true, "noDocumentAll": true}});
    assert_eq!(
        transform(input, native).code,
        transform(input, json!({})).code
    );
}

#[test]
fn unrelated_assumptions() {
    let input = "const value = x ?? 0";
    let baseline = transform(input, json!({"target": "es2019"}));
    let options = json!({
        "target": "es2019",
        "assumptions": {
            "privateFieldsAsProperties": true,
            "privateFieldsAsSymbols": true,
            "arrayLikeIsIterable": true,
            "iterableIsArray": true
        }
    });
    let output = transform(input, options);
    assert!(output.diagnostics.is_empty());
    assert_eq!(output.code, baseline.code);
}

#[test]
fn polyfill_targets() {
    let usage = json!({"mode":"usage-global","coreJs":"3.38"});
    let source = "Promise.resolve(0)";
    let modern = transform(source, json!({"polyfill":usage}));
    assert!(!modern.code.contains("core-js"));

    let inherited = transform(source, json!({"target":{"ie":"11"},"polyfill":usage}));
    assert!(inherited.code.contains("es.promise.js"));

    let explicit = json!({"mode":"usage-global","coreJs":"3.38","target":"ie 11"});
    let output = transform(source, json!({"target":"es2015","polyfill":explicit}));
    assert!(output.code.contains("es.promise.js"));

    let edition = transform(source, json!({"target":"es2015","polyfill":usage}));
    assert!(!edition.diagnostics.is_empty());

    let enabled = transform(source, json!({"polyfill":true}));
    assert!(!enabled.diagnostics.is_empty());

    let old = json!({"mode":"usage-global","coreJs":"2.6"});
    let version = transform(source, json!({"polyfill":old}));
    assert!(!version.diagnostics.is_empty());

    let invalid = json!({"mode":"entry-global","coreJs":"3.38","modules":{"invalid":true}});
    let module = transform(source, json!({"polyfill":invalid}));
    assert!(!module.diagnostics.is_empty());

    let modules = json!({"es.map": true, "es.promise":false});
    let forced =
        json!({"mode":"usage-global","coreJs":"3.38","target":{"ie":"11"},"modules":modules});
    let output = transform(source, json!({"polyfill":forced}));
    assert!(output.code.contains("es.map.js"));
    assert!(!output.code.contains("es.promise.js"));

    let query =
        json!({"mode":"entry-global","coreJs":"3.38","target":"chrome > 999","modules":modules});
    let output = transform("import 'core-js';", json!({"polyfill":query}));
    assert!(output.diagnostics.is_empty());
    assert!(output.code.contains("core-js"));
    assert!(!output.code.contains("modules/"));
}
