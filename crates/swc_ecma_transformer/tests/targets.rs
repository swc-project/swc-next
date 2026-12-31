use serde_json::{Value, json};
use swc_next::js::{JsOutput, transformer::transform_js_v2};
use swc_next_allocator::Allocator;
use swc_next_ecma_parser::{NoTokenParserConfig, Options, Parser};
use swc_next_ecma_transformer::{Feature, FeatureSet, TransformerOptions, normalize::Normalizer};

fn transform(source: &str, config: Value) -> JsOutput {
    let options = serde_json::from_value(json!({"transformer": config})).unwrap();
    transform_js_v2(source, options)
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

    let mixed = FeatureSet::from_engines([("chrome", "66"), ("node", "9.10")]).unwrap();
    assert!(!mixed.contains(Feature::OptionalCatchBinding));

    let unknown = FeatureSet::from_engines([("ie", "11")]).unwrap();
    assert_eq!(unknown, FeatureSet::empty());

    let mut options = TransformerOptions::default();
    options.features.set(Feature::OptionalCatchBinding, true);
    assert!(options.should_lower(Feature::OptionalCatchBinding));
    assert_eq!(options.supported, FeatureSet::all());

    options.features.set(Feature::OptionalCatchBinding, false);
    assert!(!options.should_lower(Feature::OptionalCatchBinding));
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
fn invalid_targets() {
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
    Normalizer::prepare(&mut input.ast, options)
}

#[test]
fn skip_lowering() {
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
    assert!(!needs_transform("const re = /dot/s", &es2018));
    assert!(needs_transform("const re = /index/d", &es2018));

    let source = "let same; let same;";
    let options = serde_json::from_value(json!({"parser": {"semanticErrors": true}})).unwrap();
    let result = transform_js_v2(source, options);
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
