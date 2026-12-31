//! Check observable behavior independently of formatting and temporary names.
use std::{path::Path, time::Duration};

use js_exec::{ExecOutcome, eval_js};
use serde_json::{Value, json};
use swc_next::js::transformer::transform_js_v2;

fn compile(source: &str, options: Value) -> String {
    let result = transform_js_v2(source, serde_json::from_value(options).unwrap());
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result.code
}

fn transform(source: &str, config: Value) -> String {
    compile(
        source,
        json!({"filename": "input.mjs", "transformer": config}),
    )
}

fn execute(source: &str) -> String {
    let entry = Path::new(env!("CARGO_MANIFEST_DIR")).join("input.mjs");
    let source = source.replace("@swc-next/helpers", "../../packages/helpers/esm/index.js");
    match eval_js(&entry, None, &source, true, Duration::from_secs(2)) {
        ExecOutcome::Ok(stdout) => stdout,
        outcome => panic!("{outcome:?}\n{source}"),
    }
}

fn equivalent(source: &str, target: &str) -> String {
    let output = transform(source, json!({"target": target}));
    assert_eq!(execute(&output), execute(source), "{output}");
    output
}

#[test]
fn logical_assignment() {
    let source = "let x; x ??= value";
    let modern = transform(source, json!({"target": "es2021"}));
    assert!(modern.contains("x ??= value"));

    let partial = transform(source, json!({"target": "es2020"}));
    assert!(partial.contains("x ?? (x = value)"));

    let lowered = transform(source, json!({"target": "es2019"}));
    assert!(!lowered.contains("??"));

    let options = json!({"target": "es2019", "features": {"nullish-coalescing-operator": false}});
    assert_eq!(transform(source, options), partial);

    let options = json!({"target": "es2019", "features": {"logical-assignment-operators": false}});
    assert_eq!(transform(source, options), modern);

    let source = r#"
        for (const value of [null, undefined, 0, false, ""]) {
            const obj = { get x() { console.log("get"); return value; }, set x(v) { console.log("set", v); } };
            const getObj = () => (console.log("base"), obj);
            const key = () => (console.log("key"), { [Symbol.toPrimitive]() { console.log("convert"); return "x"; } });
            const rhs = () => (console.log("rhs"), 10);
            console.log(getObj()[key()] ??= rhs());
        }"#;
    let output = equivalent(source, "es2019");
    assert!(!output.contains("??"));

    let input = "let obj = { get x() { obj = {}; return false }, set x(v) { console.log(v) } }; obj.x ||= 42";
    let output = equivalent(input, "es2020");
    assert!(!output.contains("||="));

    let input = "let obj = {x: 1}; const f = (x = obj.x &&= 2) => x; console.log(f(), obj.x)";
    let output = equivalent(input, "es2019");
    assert!(!output.contains("&&="));
}

#[test]
fn nullish_coalescing() {
    let input = "let _ref; const f = a => a.x ?? 123; console.log(f({x: 0}), f({}))";
    let output = equivalent(input, "es2019");
    assert!(!output.contains("??"));

    let input = "function f(x = [1].pop() ?? 2) { return x } console.log(f())";
    let output = equivalent(input, "es2019");
    assert!(!output.contains("??"));

    let input = "Object.defineProperty(globalThis, 'x', {get() {console.log('get'); return 1}}); console.log(x ?? 42)";
    let output = equivalent(input, "es2019");
    assert!(!output.contains("??"));

    let options = json!({"target": "es2019", "assumptions": {"noDocumentAll": true}});
    let output = transform("const n = read() ?? 0", options);
    assert!(output.contains(" != null"));
    assert!(!output.contains("void 0"));
}

#[test]
fn exponentiation() {
    let input = "let a = [2], i = 0; console.log(a[i++] **= 2 ** 3, a, i)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("**"));

    let input = "const Math = {}; console.log(2 ** 3)";
    let output = equivalent(input, "es2015");
    assert!(output.contains(".pow("));

    let input = "class A { get x() { return 2 } set x(v) { console.log(v) } } class B extends A { f() { super.x **= 3 } } new B().f()";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("**"));
}

#[test]
fn optional_chaining() {
    let input = "try { throw 1 } catch { console.log(({x: 1})?.x) }";
    let output = equivalent(input, "es2019");
    assert!(output.contains("catch {"));
    assert!(!output.contains("?."));

    let input = r#"
        let obj = { value: 1, get method() {
            console.log("getter");
            obj = null;
            function log(x) { console.log(this.value, x); }
            log.call = null;
            return log;
        }};
        const key = () => (console.log("key"), "method");
        const arg = () => (console.log("arg"), 3);
        for (let i = 0; i < 2; i++) console.log(obj?.[key()]?.(arg()));"#;
    let output = equivalent(input, "es2019");
    assert!(!output.contains("?."));

    let input = "class A { m() { return this.x } } class B extends A { f() { this.x = 1; return super.m?.() } } console.log(new B().f())";
    let output = equivalent(input, "es2019");
    assert!(!output.contains("?."));

    let input =
        "const v = { key: 'a', m() { return this.key } }; console.log((v?.m)(), (v?.m)?.())";
    let output = equivalent(input, "es2019");
    assert!(!output.contains("?."));

    let input = "for (const item of [null, {x: {y: 42}}]) console.log(delete item?.x.y, item)";
    let output = equivalent(input, "es2019");
    assert!(!output.contains("?."));

    let input = "const get = (x = [].pop()?.a.b) => x; console.log(get())";
    let output = equivalent(input, "es2019");
    assert!(!output.contains("?."));

    let input = "const secret = 1; console.log(eval?.('typeof secret'))";
    let output = equivalent(input, "es2019");
    assert!(!output.contains("?."));
}

#[test]
fn nested_static_blocks() {
    let input = "const A = class { static { console.log(this.name) } f() { return class { static { console.log('inner') } } } }; new A().f()";
    let options = json!({"features": {"class-static-block": true}});
    let output = transform(input, options);
    assert_eq!(execute(&output), execute(input));
    assert!(!output.contains("static {"));
}

#[test]
fn object_spread() {
    let input = r#"
        const source = { get a() { console.log("get a"); return 1 }, get b() { delete this.c; return 2 }, c: 3 };
        const key = Symbol("key");
        const result = { ...source, [key]: (console.log("key"), 4), get x() { return this.a }, ...null };
        console.log(result.a, result.b, result.c, result.x, result[key]);"#;
    let output = equivalent(input, "es2017");
    assert!(!output.contains("..."));

    let input = r#"
        const proto = { get x() { return 42 }, set key(v) { throw v } };
        const source = { key: 1, ["__proto__"]: null };
        const result = { __proto__: proto, ...source, method() { return super.x } };
        console.log(result.key, result.method(), result.__proto__, Object.getPrototypeOf(result) === proto);"#;
    let output = equivalent(input, "es2017");
    assert!(!output.contains("..."));

    let options = json!({"target": "es2017", "assumptions": {"setSpreadProperties": true}});
    let output = transform("const obj = { ...a, ...b }", options);
    assert!(output.contains("Object.assign("));
}

#[test]
fn jsx_props() {
    let options = json!({"filename": "input.tsx", "parser":{"sourceType":"module"}, "transformer": {"target": "es2017", "jsx": {"runtime": "classic"}}});
    let input = "const view = <Card {...props} title={user?.name as string} />";
    let output = compile(input, options);
    assert!(!output.contains("?."));
    assert!(!output.contains("..."));
    assert!(!output.contains("as string"));
    assert!(!output.contains("<Card"));
    let setup = "const Card = 1, props = { id: 2 }, user = { name: 'Ada' }, React = { createElement: (type, p) => [type, p.id, p.title] };";
    let result = execute(&format!("{setup}\n{output}\nconsole.log(view);"));
    assert_eq!(result, "[1, 2, \"Ada\"]\n");
}

fn tsx(source: &str, config: Value) -> String {
    compile(
        source,
        json!({"filename":"input.tsx", "parser":{"sourceType":"module"}, "transformer":config}),
    )
}

#[test]
fn tsx_composition() {
    let input = "const view = <Card {...props} title={user?.name as string} />";
    let output = tsx(input, json!({"target": "es2017"}));
    assert_eq!(output.matches("react/jsx-runtime").count(), 1);
    assert!(!output.contains("?."));
    assert!(!output.contains("..."));
    assert!(!output.contains("as string"));
    assert!(!output.contains("<Card"));

    let output = tsx(input, json!({"target": "es2017", "jsx": false}));
    assert!(output.contains("<Card"));
    assert!(output.contains("...props"));
    assert!(!output.contains("?."));
    assert!(!output.contains("as string"));

    let output = tsx(input, json!({"target": "es2017", "typescript": false}));
    assert!(output.contains("as string"));
    assert!(!output.contains("<Card"));
    assert!(!output.contains("?."));
    assert!(!output.contains("..."));
}

#[test]
fn jsx_runtime_imports() {
    let input = "import React from 'react'; export const view = <div />";
    let output = tsx(input, json!({"jsx": {"runtime":"classic"}}));
    assert!(output.contains("import React"));
    assert!(output.contains("React.createElement"));

    let output = tsx(input, json!({"jsx": {"runtime":"automatic"}}));
    assert!(!output.contains("import React"));
    assert!(output.contains("react/jsx-runtime"));

    let input =
        "/** @jsxRuntime classic\n * @jsx h */\nimport {h} from 'ui'; export const view = <div />";
    let output = tsx(input, json!({"jsx": {"runtime":"automatic"}}));
    assert!(output.contains("from \"ui\""));
    assert!(output.contains("h(\"div\""));
    assert!(!output.contains("react/jsx-runtime"));

    let input = "import React from 'react'; export const view = <div />";
    let output = tsx(
        input,
        json!({"jsx":{"runtime":"classic","pragma":"import.meta.h"}}),
    );
    assert!(output.contains("import.meta.h("));
    assert!(!output.contains("import React"));
}
