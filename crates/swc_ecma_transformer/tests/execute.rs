//! Check observable behavior independently of formatting and temporary names.
mod support;

use std::{path::Path, time::Duration};

use js_exec::{ExecOutcome, eval_js};
use serde_json::{Value, json};
use swc_next::js::transformer::checks::transform_js_v2;

fn compile(source: &str, options: Value) -> String {
    let result = transform_js_v2(source, serde_json::from_value(options).unwrap()).unwrap();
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

/// Check behavior across the entire range, then return the requested
/// edition's code for assertions about its syntax.
fn equivalent(source: &str, inspect: &str) -> String {
    let expected = execute(source);
    let mut selected = None;
    let mut previous = None;
    for (target, _) in support::presets() {
        let output = transform(source, json!({"target": target}));
        // Adjacent editions often emit the same program.
        if previous.as_ref() != Some(&output) {
            assert_eq!(execute(&output), expected, "{target}\n{output}");
        }
        if target == inspect {
            selected = Some(output.clone());
        }
        previous = Some(output);
    }
    selected.expect("expected an edition preset")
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

    let force = json!({"logical-assignment-operators": true, "nullish-coalescing-operator": true});
    let options = json!({"target": "esnext", "features": force});
    assert_eq!(transform(source, options), lowered);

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

    let input = "const _ref = {x: 1}; globalThis._ref2 = 2; console.log(_ref.x ?? 0, _ref2)";
    equivalent(input, "es2019");

    let input = "function f(x = [1].pop() ?? 2) { return x } console.log(f())";
    let output = equivalent(input, "es2019");
    assert!(!output.contains("??"));

    let input = "Object.defineProperty(globalThis, 'x', {get() {console.log('get'); return 1}}); console.log(x ?? 42)";
    let output = equivalent(input, "es2019");
    assert!(!output.contains("??"));

    let input = "function f(x) { return x ?? undefined } console.log(f(null), f(), f(false), f(0))";
    let output = equivalent(input, "es2019");
    assert!(output.contains("!== null"));
    assert!(!output.contains("void 0"));

    let input = "let i = 0; console.log(i++ ?? undefined, i)";
    let output = equivalent(input, "es2019");
    assert!(!output.contains("void 0"));

    let input = "function f(undefined, x) { return x ?? undefined } console.log(f(5))";
    equivalent(input, "es2019");

    let options = json!({"target":"es2019","define":{"undefined":"42"}});
    let output = transform("const x = void 0; console.log(x ?? undefined)", options);
    assert_eq!(execute(&output).trim(), "42");

    let options = json!({"filename":"input.cjs","transformer":{"target":"es2019"}});
    let input = "const x = void 0; with ({undefined: 3}) { console.log(x ?? undefined) }";
    let output = compile(input, options);
    assert_eq!(run_commonjs(&output, "", ""), run_commonjs(input, "", ""));

    let options = json!({"target": "es2019", "assumptions": {"noDocumentAll": true}});
    let output = transform("const n = read() ?? 0", options);
    assert!(output.contains(" != null"));
    assert!(!output.contains("void 0"));
}

#[test]
fn numeric_separator() {
    let input = "console.log(0xFF_FF, 0b10_10, 0o12_34, 1_2.3_4e1_0, 1_000..toString())";
    let output = equivalent(input, "es2020");
    assert!(!output.contains('_'));
    assert!(output.contains("0xFFFF"));

    let input = "console.log({ 1_000: 0xFF_FF, [0b1_0]: 0o1_2 })";
    let output = equivalent(input, "es2015");
    assert!(!output.contains('_'));
}

#[test]
fn bigint() {
    let input = "console.log(123456789012345678901n, 0xFF_FFn, 0o77n, 0b11n)";
    let output = equivalent(input, "es2019");
    assert!(output.contains("BigInt(\"123456789012345678901\")"));
    assert!(!output.contains("FF_FF"));

    let input = "function read(BigInt, globalThis) { return 123n } console.log(read())";
    let output = equivalent(input, "es2015");
    assert!(output.contains("_intrinsics.BigInt"));

    let input = "const { 0x10n: x, ...rest } = { 16n: 42, 1n: 2 }; console.log(x, rest)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("BigInt("));

    let input = "class C { 0x10n() { return 1n } } console.log(new C()[16]())";
    equivalent(input, "es2015");
}

#[test]
fn exponentiation() {
    let input = "let a = [2], i = 0; console.log(a[i++] **= 2 ** 3, a, i)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("**"));

    let input = "function pow(Math, globalThis) {return 2 ** 3} console.log(pow())";
    let output = equivalent(input, "es2015");
    assert!(output.contains(".pow("));

    let input = "class A { get x() { return 2 } set x(v) { console.log(v) } } class B extends A { f() { super.x **= 3 } } new B().f()";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("**"));

    let input = "console.log(2n ** 64n, 0n ** 0n)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("**"));
    assert!(!output.contains("2n"));

    let input = "const a = [2n]; let i = 0; console.log(a[i++] **= 3n, i, a)";
    equivalent(input, "es2015");

    let input = "function pow(x, y) { return x ** y } console.log(pow(Object(2n), 8n), pow(-0, 3))";
    equivalent(input, "es2015");

    let input = "const pow = x => x ** Infinity; console.log(pow(2), pow(1))";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("@swc-next/helpers"));

    let input = "const pow = x => NaN ** x; console.log(pow(0), pow(1))";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("@swc-next/helpers"));

    let input = "function pow(NaN, x) { return NaN ** x } console.log(pow(2n, 3n))";
    equivalent(input, "es2015");

    let input = "let x = 2; x **= undefined; console.log(x)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("@swc-next/helpers"));

    let options = json!({"filename":"input.cjs","transformer":{"target":"es2015"}});
    let input = r#"eval("var Infinity = 3n"); function pow(x) { "use strict"; return x ** Infinity } console.log(pow(2n))"#;
    let output = compile(input, options);
    assert_eq!(run_commonjs(&output, "", ""), run_commonjs(input, "", ""));

    let input = "try { console.log(2n ** -1n) } catch (e) { console.log(e.name) }";
    equivalent(input, "es2015");

    let input = "try { console.log(2n ** 1) } catch (e) { console.log(e.name) }";
    equivalent(input, "es2015");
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

    let input = "const obj = {}; console.log((obj?.missing)?.())";
    let output = equivalent(input, "es2019");
    assert!(!output.contains("?."));

    let input = "const obj = { x: 3, m() { return this.x } }; obj.m.bind = null; const f = (x = (obj?.m)()) => x; console.log(f())";
    let output = equivalent(input, "es2019");
    assert!(!output.contains("?."));

    let input = "const obj = { m: 0 }; let n = 0; try { (obj?.m)(++n) } catch (e) { console.log(e.name, n) }";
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
fn private_optional_chaining() {
    let input = "class C { #x = 42; read(get, x = get()?.#x) { return x } } const c = new C; console.log(c.read(() => c), c.read(() => null))";
    let output = equivalent(input, "es2020");
    assert!(!output.contains("?.#x"));

    let input = "class C { #m() { return this === c } read(o, x = (o?.value.#m)?.()) { return x } } const c = new C; console.log(c.read({value:c}), c.read(null))";
    let output = equivalent(input, "es2021");
    assert!(!output.contains(".#m"));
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
    let output = transform("const obj = { ...a, ...b }", options.clone());
    assert!(output.contains("Object.assign("));

    let input = "const o = { ...{}, get x() { console.log(1); return 2 } }; console.log(Object.getOwnPropertyDescriptor(o, 'x').value)";
    let output = transform(input, options);
    assert_eq!(execute(&output), "1\n2\n");

    let input = "let n = 0; const a = {get a() {return ++n}}; const o = {...a, ...a, n, get x() {return n}}; n++; console.log(o.a, o.n, o.x)";
    let pure = json!({"target":"es2015", "assumptions":{"pureGetters":true}});
    let output = transform(input, pure);
    assert_eq!(execute(&output), "2 0 3\n");

    let input = "const a = {x:1}; const b = {...a, y:a.x++}; console.log(b.x, b.y)";
    let loose =
        json!({"target":"es2015", "assumptions":{"setSpreadProperties":true,"pureGetters":true}});
    let output = transform(input, loose);
    assert_eq!(output.matches("Object.assign(").count(), 1);
    assert_eq!(execute(&output), "2 1\n");
}

#[test]
fn object_spread_super() {
    let input = "const o = { ...{}, get value(){ return super.x } }; Object.setPrototypeOf(o, {x:42}); console.log(o.value)";
    let output = equivalent(input, "es2017");
    assert!(output.contains("_object_spread_home"));

    let input = "const o = { ...{}, m(){ return super.x }, ...{}, __proto__:{x:42} }; console.log(o.m(), o.m.name)";
    equivalent(input, "es2015");

    let input = "const o = { get x(){ return super.x }, ...{}, set x(v){ super.x = v } }; Object.setPrototypeOf(o, {get x(){return this.y}, set x(v){this.y=v}}); o.x = 42; console.log(o.x, Object.getOwnPropertyDescriptor(o, 'x').set.name)";
    equivalent(input, "es2015");

    let input = "const key = { toString(){ console.log('key'); return 'm' } }; const o = { ...{get x(){console.log('spread')}}, [key](){return super.x}, z:console.log('end') }; console.log(Object.keys(o), o.m.name)";
    equivalent(input, "es2015");

    let input = "const k = Symbol('tag'); const o = { ...{}, [k](){ return () => super.x } }; const read = o[k](); Object.setPrototypeOf(o, {x:42}); console.log(o[k].name, read())";
    equivalent(input, "es2015");

    let input = "const a = [1,2].map(x => ({ ...{}, m(){return super.x}, __proto__:{x} })); console.log(a[0].m.call(a[1]), a[1].m())";
    equivalent(input, "es2015");

    let input = "const o = { ...{}, async f(){ return super.x } }; Object.setPrototypeOf(o, {x:42}); o.f().then(console.log)";
    equivalent(input, "es2015");

    let input = "const o = { x(){return super.x}, ...{}, f(){return this.x()} }; Object.setPrototypeOf(o, {x:42}); console.log(o.f())";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("_object_spread_home"));

    let input = "const o = { ...{}, m(){return eval('super.x')} }; Object.setPrototypeOf(o, {x:42}); console.log(o.m())";
    equivalent(input, "es2015");
}

#[test]
fn object_spread_accessors() {
    let input = "const k = 'x'; const o = { get x(){ return 1 }, ...{}, [k]: 2, set x(v){} }; console.log(o.x)";
    equivalent(input, "es2015");

    let pure = json!({"target":"es2015", "assumptions":{"pureGetters":true}});
    let output = transform(input, pure);
    assert_eq!(execute(&output), execute(input));

    let input = "const o = { ...{}, get x(){return super.x}, ...{}, x:1, set x(v){} }; Object.setPrototypeOf(o, {x:42}); console.log(o.x)";
    equivalent(input, "es2015");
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
fn tsx_targets() {
    let input =
        "export const view = (user?: User) => <div {...user} title={user?.name ?? 'guest'} />";
    let setup = "modules['react/jsx-runtime'] = { jsx: (_, props) => props.title }";
    let check = "console.log(result.view(), result.view({name:'Ada'}))";
    for (name, year) in support::presets() {
        for format in ["preserve", "commonjs", "amd", "umd", "systemjs"] {
            let options = json!({"target":name, "module":format, "jsx":{"runtime":"automatic"}});
            let output = tsx(input, options);
            assert!(!output.contains("<div"));
            assert!(!output.contains("User"));
            assert_eq!(output.contains("...user"), year.is_none_or(|y| y >= 2018));
            assert_eq!(output.contains("?."), year.is_none_or(|y| y >= 2020));
            assert_eq!(output.contains("??"), year.is_none_or(|y| y >= 2020));
            if format == "preserve" {
                assert!(output.contains("export const view"));
            } else {
                let logs = run_module(format, &output, setup, check);
                assert_eq!(logs, "guest Ada", "{name} {format}");
            }
        }
    }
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
fn const_enum_access() {
    for (target, year) in support::presets() {
        let options = json!({"target": target});

        let input = "const enum E { A = 42 } console.log(E!!?.['A']!!.toString())";
        let output = tsx(input, options.clone());
        assert!(!output.contains("var E"));
        assert!(!output.contains("?."));
        assert_eq!(execute(&output), "42\n");

        let input = "const enum E { A = 42 } console.log(E?.A?.toString())";
        let output = tsx(input, options.clone());
        assert!(!output.contains("var E"));
        assert_eq!(output.contains("?."), year.is_none_or(|y| y >= 2020));
        assert_eq!(execute(&output), "42\n");

        let input = "declare namespace N { const enum E { A = 42 } } console.log(N?.E!.A)";
        let output = tsx(input, options.clone());
        assert_eq!(execute(&output), "42\n");

        let input = "const enum E { A = 42 } console.log(delete E?.A, 'A' in E)";
        let output = tsx(input, options);
        assert_eq!(execute(&output), "true false\n");
    }
}

#[test]
fn jsx_runtime_imports() {
    let input = "import React from 'react'; export const view = <div />";
    let output = tsx(input, json!({"jsx":{"preserve":true,"pure":true}}));
    assert!(output.contains("import React"));
    assert!(output.contains("<div"));
    assert!(!output.contains("jsx-runtime"));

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

#[test]
fn preserved_jsx() {
    let preserve = json!({"jsx":false, "target":"es2015"});
    let classic = json!({"jsx":{"runtime":"classic"}});
    let input = "/** @jsx _ref */\nconst el = <X title={get()?.title} />";
    let output = tsx(input, preserve.clone());
    assert!(output.starts_with("/** @jsx _ref */"));
    assert!(!output.contains("var _ref;"));
    let lowered = tsx(&output, classic.clone());
    assert!(lowered.contains("_ref(X,"));

    let input = "/** @jsx h */\n'use client';\nimport { h } from 'ui'; export const el = <div />";
    let output = tsx(input, preserve);
    let lowered = tsx(&output, classic.clone());
    assert!(lowered.contains("import { h }"));
    assert!(lowered.contains("h(\"div\""));

    let refresh = json!({"jsx":{"preserve":true,"refresh":true,"development":true}});
    let input = "/** @jsx _s */\nexport function App() { useState(); return <X/> }";
    let output = tsx(input, refresh);
    assert!(output.contains("$RefreshSig$()"));
    assert!(!output.contains("var _s ="));
    let lowered = tsx(&output, classic);
    assert!(lowered.contains("_s(X,"));

    let preserve = json!({"jsx":{"preserve":true,"pragma":"h","pragmaFrag":"F"}});
    let input = "import { h, F } from 'ui'; export const el = <><X /></>";
    let output = tsx(input, preserve);
    assert!(output.contains("import { h, F }"));
}

#[test]
fn object_rest() {
    let input = r#"
        const before = Symbol("before"), after = Symbol("after");
        const key = { [Symbol.toPrimitive](hint) { console.log("convert", hint); return before; } };
        let source = {get a() { console.log("a"); source = null; }, [before]: 2, [after]: 3, x: 4};
        const {a = (console.log("default"), 1), [key]: b, ...rest} = source;
        console.log(a, b, rest.x, rest[before], rest[after]);"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("..."));

    let input = "let obj = {a: 1, b: 2}, a; const old = obj; console.log(({a, ...obj} = obj) === old, a, obj)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("..."));

    let input = "try { const {...copy} = null; } catch (e) { console.log(e.name) }";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("..."));

    let input =
        "const {2: two, 'a': alias, ...rest} = {2: 1, a: 2, b: 3}; console.log(two, alias, rest)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("..."));

    let input = "const {...copy} = {[Symbol()]: 1}; console.log(Reflect.ownKeys(copy).length)";
    let options = json!({"target":"es2015","assumptions":{"objectRestNoSymbols":true}});
    let output = transform(input, options);
    assert_eq!(execute(&output), "0\n");

    let input = "export const {x, ...rest} = {x: 1, y: 2}; console.log(x, rest)";
    let output = equivalent(input, "es2015");
    assert!(output.contains("export { x, rest }"));

    let pure = json!({"target":"es2015", "assumptions":{"pureGetters":true}});
    let input = "const {drop, keep, ...rest} = {get drop(){throw 0}, keep:1, x:2}; console.log(keep, rest.x, 'drop' in rest)";
    let output = transform(input, pure.clone());
    assert_eq!(execute(&output), "1 2 false\n");

    let input = "const {x, ...rest} = {x:42}; console.log(eval('x'))";
    let output = transform(input, pure.clone());
    assert_eq!(execute(&output), "42\n");

    let input = "export const {x, ...rest} = {x:42};";
    let output = transform(input, pure);
    assert_eq!(execute(&output), "");
}

#[test]
fn template_literal_revision() {
    let input = r"function tag(s, x){ console.log(s[0], s[1], s.raw, x, Object.keys(s), Object.isFrozen(s), Object.isFrozen(s.raw)) } tag`\unicode${42}\n`";
    let output = equivalent(input, "es2017");
    assert!(!output.contains("tag`"));

    let input = r"const tag = s => s, make = () => () => tag`\x`; console.log(make()() === make()(), tag`\x` === tag`\x`)";
    let output = equivalent(input, "es2015");
    assert!(output.contains("_tagged_template"));

    let input = r"const o = { get tag(){ console.log('get'); return function(){ console.log(this === o) } } }; o.tag`a${console.log('arg')}\u{}`";
    let output = equivalent(input, "es2015");
    assert!(output.contains("o.tag("));

    let input = r"const o = { tag(){ return this === o } }; console.log((o?.tag)`\8`)";
    equivalent(input, "es2015");

    let input = r"class A { tag(){ return this } } class B extends A { async f(){ return super.tag`\x` === this } } new B().f().then(console.log)";
    equivalent(input, "es2015");

    let input = r"console.log(String.raw`\8${1}\\${2}\9`)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("raw`"));

    let input = r"console.log(String.raw`\n`)";
    let output = equivalent(input, "es2015");
    assert!(output.contains("raw`"));

    let input =
        r"function tag(s){ console.log(Object.isFrozen(s), Object.isFrozen(s.raw)) } tag`\x`";
    let options = json!({"target": "es2017", "assumptions": {"mutableTemplateObject": true}});
    let output = transform(input, options);
    assert_eq!(execute(&output).trim(), "false false");
}

#[test]
fn nested_rest_binding() {
    let input = "const [x, ...[y, ...[z]]] = new Set([1, 2, 3]); console.log(x, y, z)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("...["));

    let input = "function f(a, ...[b = a]) { return b } console.log(f.length, f(42))";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("...["));

    let input = "const count = (...{ length }) => length; console.log(count(1, 2))";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("...{"));

    let input = "try { throw [42] } catch ([...[x]]) { console.log(x) }";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("...["));

    let input = "for (const [x, ...{length}] of [[1,2,3]]) console.log(x, length)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("...{"));

    let input = "const [...{0: x, ...rest}] = [1, 2]; console.log(x, rest)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("...{"));
    assert!(!output.contains("...rest"));

    let input =
        "function* g(){ yield 1; console.log('done') } const [...[x, y = console.log(x)]] = g()";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("...["));

    let input = "let x; ([...[x]] = [42]); console.log(x)";
    let output = equivalent(input, "es2015");
    assert!(output.contains("...["));
}

#[test]
fn rest_parameter_scope() {
    let input = "const x = 1; function f({ ...rest }, y = x) { var x = 2; return [x, y] } console.log(f({}))";
    equivalent(input, "es2015");

    let input =
        "const x = 42; function f(...[v = x]) { class x {} return [v, x.name] } console.log(f())";
    equivalent(input, "es2015");

    let input =
        "function f(fn = () => x, ...[x]) { return fn() } console.log(f.length, f(undefined, 42))";
    equivalent(input, "es2015");

    let input = "function f({ ...r }, fn = () => r) { var r = 3; return [fn(), {r}] } console.log(f({x:1}))";
    equivalent(input, "es2015");

    let input = "function f({ ...r }, x = y, y = 1) { return x } try { f({}) } catch (e) { console.log(e.name) }";
    equivalent(input, "es2015");

    let input = "function f({ ...r }, cb = () => {}) { return cb.name } console.log(f({}))";
    equivalent(input, "es2015");

    let input = "function f({ a, ...r }) { function a() {} return typeof a } console.log(f({a:1}))";
    equivalent(input, "es2015");

    let options = json!({"filename":"input.cjs", "transformer":{"target":"es2015"}});
    let input = "function f(a, {...r}) { a = 3; return arguments[0] } console.log(f(1, {}))";
    let output = compile(input, options);
    assert_eq!(run_commonjs(&output, "", ""), run_commonjs(input, "", ""));
}

#[test]
fn async_parameters() {
    let input = "const x = 1; async function f({...r}, y = x) { var x = 2; return y } f({}).then(console.log); Promise.resolve(2).then(console.log)";
    equivalent(input, "es2015");

    let input = "const x = 1; const f = async ({...r}, y = x) => { var x = 2; return y }; f({}).then(console.log); Promise.resolve(2).then(console.log)";
    equivalent(input, "es2015");

    let input = "async function f({...r}, get = () => r) { var r = 3; return [get(), r, arguments.length] } f({x:1}).then(console.log)";
    equivalent(input, "es2015");

    let input = "async function f({...r}, get = () => r) { var r = 1; return get() } f(null).catch(e => console.log(e.name))";
    equivalent(input, "es2015");
}

#[test]
fn generator_parameters() {
    let input = "function* f({x, ...r}) { console.log('body'); yield r } const it = f({ get x(){ console.log('get') }, y:1 }); console.log('start'); console.log(it.next())";
    equivalent(input, "es2015");

    let input = "function* f(...[x = console.log('default')]) { yield x } const it = f(); console.log('start'); it.next()";
    equivalent(input, "es2015");

    let input = "function* f({...r}) { yield r } try { f(null) } catch (e) { console.log(e.name) }";
    equivalent(input, "es2015");

    let input = "function* f({...r}, args = arguments) { yield args === arguments; yield this.x } console.log([...f.call({x:2}, {})])";
    equivalent(input, "es2015");

    let input = "function* f({...r}, get = () => r) { var r = 2; yield [get(), r] } console.log([...f({x:1})])";
    equivalent(input, "es2015");

    let input =
        "const o = { __proto__:{x:42}, *f({...r}) { yield super.x } }; console.log([...o.f({})])";
    equivalent(input, "es2015");

    let input = "function* f({x, ...r}) {} try { new f({ get x(){ console.log('get') } }) } catch (e) { console.log(e.name) }";
    equivalent(input, "es2015");

    let input = "console.log(f({}) instanceof f); function* f({...r}) { yield r }";
    equivalent(input, "es2015");

    let input = "function* f({...r}) {} const g = f; f = null; console.log(Object.getPrototypeOf(g({})) === g.prototype)";
    equivalent(input, "es2015");

    let input = "async function* f({x, ...r}) { yield await x } const it = f({ get x(){ console.log('get'); return 42 } }); console.log('start'); it.next().then(console.log)";
    equivalent(input, "es2015");

    let input =
        "async function* f({...r}) { yield r } try { f(null) } catch (e) { console.log(e.name) }";
    equivalent(input, "es2015");

    let options = json!({"filename":"input.cjs", "transformer":{"target":"es2015"}});
    let input = "function* f(...[x]) { yield x } console.log(f(1) instanceof f)";
    let output = compile(input, options);
    assert_eq!(run_commonjs(&output, "", ""), run_commonjs(input, "", ""));
}

#[test]
fn nested_object_rest() {
    let input = r#"
        function* items() {
            try {
                yield { get a() { console.log("a"); return 1 }, b: 2 };
                console.log("next");
                yield 3;
                console.log("unused");
                yield 4;
            } finally { console.log("close"); }
        }
        const [{a, ...rest}, next] = items();
        console.log(a, rest, next);"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("...rest"));

    let input = r#"
        const input = {get a() {console.log("a")}, get b() {console.log("b"); return 3}, c: 4};
        const {a: {x, ...y} = { x: 1, get data() {console.log("data"); return 2} }, b, ...z} = input;
        console.log(x, y, b, z);"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("..."));

    let input = "const [{x, ...a}, y = a.n, { ...z }] = [{x: 1, n: 2}, undefined, {k: 3}]; console.log(x, a, y, z)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("...a"));
    assert!(!output.contains("...z"));

    let input = "const list = [{a: 1, b: 2}]; let obj = {}; ([{a: obj.x, ...obj.y}] = list); console.log(obj)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("...obj"));

    let input = "const [{a, ...rest} = {a: 1, b: 2}, y = rest.b] = []; console.log(a, rest, y)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("...rest"));

    let input = "const [first, ...{0: x, ...rest}] = [1, 2, 3]; console.log(first, x, rest)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("...rest"));

    let input = "let a, rest; const read = (value = ({a, ...rest} = {a: 1, b: 2})) => [value, a, rest]; console.log(read())";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("..."));
}

#[test]
fn object_rest_bindings() {
    let input = "const read = ({x, ...rest}, y = rest.y) => [x, rest, y]; console.log(read.length, read({x: 1, y: 2}))";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("...rest"));

    let input =
        "function f({a, ...rest} = {a: 2, b: 3}) { return [a, rest] } console.log(f.length, f())";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("...rest"));

    let input = "try { throw { x: 1, y: 2 } } catch ({x, ...rest}) { console.log(x, rest) }";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("..."));

    let input = "for (const {a, ...rest} of [{a: 1, b: 2}]) { const a = 3; console.log(a, rest) }";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("..."));

    let input = "let x, rest; for ({x, ...rest} of [{x: 1, y: 2}]) console.log(x, rest)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("..."));

    let input = "for (const {0: x, ...rest} in {abc: null}) console.log(x, rest)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("..."));
}

#[test]
fn object_rest_loop_bindings() {
    let input = r#"const x = "outer"; try { for (const {x, ...rest} of [{x}]) console.log(x) } catch (e) { console.log(e.name) }"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("...rest"));

    let input = "const rest = 0; let read; outer: for (let {x, ...rest} of (read = () => rest, [{x: 1}])) { console.log(x); continue outer } try { read() } catch (e) { console.log(e.name) }";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("...rest"));

    let input = r#"const x = "outer"; try { for (const {0: x, ...rest} in {[x]: 1}) console.log(x) } catch (e) { console.log(e.name) }"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("...rest"));

    let input = r#"const x = 1; try { for (const {x, ...rest} of [eval("x")]) console.log(x) } catch (e) { console.log(e.name) }"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("...rest"));

    let input = "for (const {x, ...rest} of [1].map(x => ({x}))) console.log(x, rest)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains(" in "));
}

#[test]
fn export_namespace_from() {
    let input = "const _lib = 1; export * as lib from './lib.js'";
    let output = transform(input, json!({"target": "es2019"}));
    assert!(output.contains("import * as _lib2"));
    assert!(output.contains("export { _lib2 as lib }"));

    let output = transform(input, json!({"target": "es2020"}));
    assert!(output.contains("export * as lib"));

    let input = "export * as \"not-an-id\" from './data.json' with { type: 'json' }";
    let output = transform(input, json!({"target": "es2019"}));
    assert!(output.contains("import * as _namespace"));
    assert!(output.contains("with { type: \"json\" }"));
    assert!(output.contains("as \"not-an-id\""));

    let input = "export * from './lib.js'";
    let output = transform(input, json!({"target": "es2015"}));
    assert!(!output.contains("import"));
}

#[test]
fn regexp_dot_all() {
    let input = r#"console.log(/^.$/su.test("💡"))"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("new RegExp("));

    let input = r#"const re = /^\.[.].$/s; console.log(re.test("..\n"), re.test("ab\n"))"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("new RegExp("));

    let input = r#"const re = /^.(?s:.(?-s:.).).$/; console.log(re.test("a\nb\nc"), re.test("a\n\n\nc"), re.test("\n\nb\nc"))"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("(?s"));
    assert!(!output.contains("(?-s"));

    let input = r#"const re = /^.(?-s:.(?s-:.).).$/s; console.log(re.test("\na\nb\n"), re.test("\n\n\nb\n"))"#;
    let output = equivalent(input, "es2024");
    assert!(output.contains("$/s"));
    assert!(!output.contains("(?-s"));

    let output = transform(input, json!({"features":{"dotall-regex":true}}));
    assert!(output.contains("(?-s"));
    assert_eq!(execute(&output), execute(input));

    let input = r#"console.log(/^[[x].].$/sv.test(".\n"))"#;
    let output = equivalent(input, "es2015");
    assert!(output.contains("$/u"));

    let input = r#"console.log(/(?s:.)(?-s:.)/sv.test("\na"))"#;
    let options = json!({"features":{"unicode-sets-regex":true}});
    let output = transform(input, options);
    assert_eq!(execute(&output), execute(input));
    assert!(output.contains("(?s:.)(?-s:.)"));

    let input = r#"const re = /(?-s:.)a$/su; console.log(re.test("💡a"), re.test("\na"))"#;
    let output = equivalent(input, "es2024");
    assert!(!output.contains("new RegExp("));
}

#[test]
fn regexp_modifiers() {
    let input = r#"console.log(/(?ims:^a.)/s.test("A\n"))"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("new RegExp("));

    let input = r#"const re = /(?m:^a)$/; console.log(re.test("\na"), re.test("\na\n"))"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("(?<="));
    assert!(!output.contains("new RegExp("));

    let input = r#"const re = /^x|(?m:^a$)/; console.log(re.test("\nx"), re.test("\ra\u2029"))"#;
    let output = equivalent(input, "es2015");
    assert!(output.contains("new RegExp("));

    let output = transform(input, json!({"target":"es2018"}));
    assert!(!output.contains("new RegExp("));

    let input = r#"const re = /(?i:ks)(?-i:X)/u; console.log(re.test("KſX"), re.test("Kſx"))"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("new RegExp("));

    let input = r#"const re = /(?-i:a)b/i; console.log(re.test("aB"), re.test("Ab"))"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("new RegExp("));

    let input = r#"const re = /(?i:[a-z0-9_]+)X/u; console.log(re.test("KſX"), re.test("A1_X"), re.test("ax"))"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("new RegExp("));

    let input = r#"const re = /(a)(?i:\1)/; console.log(re.test("aA"), re.test("Aa"))"#;
    let output = equivalent(input, "es2015");
    assert!(output.contains("new RegExp("));
}

#[test]
fn regexp_captures() {
    let input = r#"const re = /(x)(?<n>a)\k<n>0/; console.log(re.exec("xaa0").groups.n, re.source, re.test("xaa"))"#;
    let output = equivalent(input, "es2015");
    assert!(output.contains("._named_regexp("));
    assert!(output.contains(r"(?:\\2)0"));

    let input = r#"const m = /(?<__proto__>x)(?<constructor>y)?/d.exec("x"); console.log(Object.getPrototypeOf(m.groups), m.groups.__proto__, "constructor" in m.groups, m.indices.groups.__proto__ === m.indices[1])"#;
    let output = equivalent(input, "es2015");
    assert!(output.contains("._named_regexp("));

    let input = r#"console.log("ab".replace(/(?<n>a)|(?<n>b)/g, "$$<n>:$<n>2:$1:$2:$<missing>"))"#;
    let output = equivalent(input, "es2024");
    assert!(output.contains("._named_regexp("));

    let input = r#"const re = /^(?:(?<n>a)|(?:(?<n>b)|(?<n>c)))\k<n>+$/; console.log(re.test("aa"), re.test("bbb"), re.exec("cc").groups.n, re.test("ab"))"#;
    let output = equivalent(input, "es2024");
    assert!(output.contains(r"(?:\\1\\2\\3)+"));

    let input = r#"console.log("ab".replace(/(?<n>a)(b)/g, (all, a, b, offset, input, groups) => groups.n + offset))"#;
    let output = equivalent(input, "es2015");
    assert!(output.contains("._named_regexp("));

    let input = r#"console.log(Array.from("AaA".matchAll(/(?<n>a)/gi), m => m.groups.n))"#;
    let output = equivalent(input, "es2015");
    assert!(output.contains("._named_regexp("));

    let input = r#"console.log(/(?s:(?<n>.))\k<n>/.exec("\n\n").groups.n)"#;
    let output = equivalent(input, "es2015");
    assert!(output.contains("._named_regexp("));
    assert!(!output.contains("(?s"));

    let input = r#"console.log(/(?m:^(?<$>a)\k<$>)$/.exec("\naa").groups.$)"#;
    let output = equivalent(input, "es2015");
    assert!(output.contains("._named_regexp("));

    let input = r#"const re = /(?<x>a)(?<x>b)/"#;
    let output = transform(input, json!({"target":"es2015"}));
    assert!(output.contains("new RegExp("));

    let input = r#"const re = /(?<x>a)(?:b|(?<x>c))/"#;
    let output = transform(input, json!({"target":"es2024"}));
    assert!(output.contains("new RegExp("));

    let input = r#"const re = /(?<x>a)\k<missing>/"#;
    let output = transform(input, json!({"target":"es2015"}));
    assert!(output.contains("new RegExp("));
}

#[test]
fn regexp_unicode_properties() {
    let input = r#"console.log(/\p{Letter}/u.test("λ"))"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains(r"\p{"));

    let input = r#"const re = /^\p{sc=Hira}\p{Script_Extensions=Hiragana}$/u; console.log(re.test("あー"), re.test("ーー"))"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains(r"\p{"));

    let input = r#"const re = /^\P{Lowercase_Letter}$/iu; console.log(re.test("a"), re.test("A"), re.test("1"))"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains(r"\P{"));

    let input = r#"const re = /^[^\p{gc=Ll}\p{space}]$/iu; console.log(re.test("A"), re.test("1"), re.test(" "))"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains(r"\p{"));

    let input = r#"const re = /^\p{Cs}$/u; console.log(re.test("\ud800"), re.test("\udc00"), re.test("💡"))"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains(r"\p{"));

    let input = r#"console.log(/(?<n>\p{AHex}+)\k<n>/u.exec("1A1A").groups.n)"#;
    let output = equivalent(input, "es2015");
    assert!(output.contains("._named_regexp("));
    assert!(!output.contains(r"\p{"));

    let input = r#"const re = /\p{sc=Jpan}/u"#;
    let output = transform(input, json!({"target":"es2015"}));
    assert!(output.contains("new RegExp("));

    let input = r#"const re = /\p{upper_case}/u"#;
    let output = transform(input, json!({"target":"es2015"}));
    assert!(output.contains("new RegExp("));
}

#[test]
fn regexp_unicode_sets() {
    let input = r#"const re = /^[[a-z]--[aeiou]]+$/v; console.log(re.test("sky"), re.test("key"))"#;
    let output = equivalent(input, "es2015");
    assert!(output.contains("$/u"));
    assert!(!output.contains("--"));

    let input = r#"const re = /^[\p{Letter}&&\p{ASCII}]$/v; console.log(re.test("a"), re.test("λ"), re.test("5"))"#;
    let output = equivalent(input, "es2023");
    assert!(output.contains("[A-Za-z]"));

    let input =
        r#"const re = /^[[a-z]--[A-K]]$/iv; console.log(re.test("K"), re.test("ſ"), re.test("X"))"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("--"));

    let input = r#"const re = /^\P{Lowercase_Letter}$/iv; console.log(re.test("A"), re.test("a"), re.test("1"))"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains(r"\P{"));

    let input =
        r#"const re = /(?i:[\p{sc=Grek}&&[Σ]])X/v; console.log(re.test("ςX"), re.test("σx"))"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("(?i"));
    assert!(!output.contains("&&"));

    let input =
        r#"const re = /[\p{ASCII}&&\p{Letter}]/iv; console.log(re.test("K"), re.test("K"))"#;
    let output = equivalent(input, "es2015");
    assert!(output.contains("new RegExp("));

    let input = r#"console.log(/\P{ASCII}/iv.test("ſ"))"#;
    let output = equivalent(input, "es2023");
    assert!(output.contains("new RegExp("));

    let input = r#"const re = /^[\q{a|b|\!|💡}--b]$/v; console.log(re.test("!"), re.test("💡"), re.test("b"))"#;
    let output = equivalent(input, "es2015");
    assert!(output.contains("$/u"));
    assert!(!output.contains(r"\q"));

    let input = r#"const re = /^[[\uD835\uDC9C]--[\u{D835}\u{DC9C}]]$/v; console.log(re.test("𝒜"), re.test("\ud835"))"#;
    let output = equivalent(input, "es2015");
    assert!(output.contains("$/u"));

    let input = r#"console.log(/^[\p{ASCII}]+$/v.test("123"))"#;
    let output = equivalent(input, "es2023");
    assert!(output.contains(r"[\p{ASCII}]+$/u"));

    let options = json!({"features":{"unicode-sets-regex":true,"unicode-regex":true}});
    let output = transform(input, options);
    assert!(output.contains("new RegExp("));
    assert!(output.contains(r#""v""#));

    let input = r#"console.log(/[[a-z]--b][\q{ab|bc}]/v.test("aab"))"#;
    let output = equivalent(input, "es2015");
    assert!(output.contains("new RegExp("));
    assert!(output.contains("[[a-z]--b]"));

    let input = r#"console.log(/\p{RGI_Emoji}/v.test("💡"))"#;
    let output = equivalent(input, "es2015");
    assert!(output.contains("new RegExp("));
}

#[test]
fn regexp() {
    let input = r#"const RegExp = null, globalThis = {}; console.log(/(?<=a).b/s.test("a\nb"))"#;
    let output = equivalent(input, "es2015");
    assert!(output.contains(".RegExp("));

    let input = r#"console.log(/(?<=x)\d+/.exec("x42")[0])"#;
    let output = equivalent(input, "es2017");
    assert!(output.contains("new RegExp("));

    let output = transform(input, json!({"target":{"safari":"16.4"}}));
    assert!(!output.contains("new RegExp("));

    let input = r#"console.log(/(?<letter>x)/d.exec("x").indices.groups.letter)"#;
    let output = equivalent(input, "es2021");
    assert!(output.contains("new RegExp("));

    let input = r#"console.log(/[(?<=)]/.test("("), /\(\?<x>/.test("(?<x>"))"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("new RegExp("));

    let input = r#"console.log(/(?<x>a)|(?<x>b)/.exec("b").groups.x)"#;
    let output = equivalent(input, "es2024");
    assert!(output.contains("._named_regexp("));

    let input = r#"console.log(/(?<x>a)|(?<\u0078>b)/.exec("b").groups.x)"#;
    let output = equivalent(input, "es2024");
    assert!(output.contains("._named_regexp("));

    let output = transform(input, json!({"target":"es2025"}));
    assert!(!output.contains("new RegExp("));
    assert!(!output.contains("._named_regexp("));

    let input = r#"const re = /(?<x>a)|(?<\u{79}>b)/u"#;
    let output = transform(input, json!({"target":"es2018"}));
    assert!(!output.contains("new RegExp("));

    let input = r#"console.log(/(?<\u{78}>a)/.exec("a").groups.x)"#;
    let output = equivalent(input, "es2019");
    assert!(output.contains("._named_regexp("));

    let input = r#"console.log(/(?<𝒜>a)\k<𝒜>/.test("aa"))"#;
    let output = equivalent(input, "es2018");
    assert!(output.contains("._named_regexp("));

    let input = r#"console.log(/(?<\uD835\uDC9C>a)/.exec("a").groups.𝒜)"#;
    let output = equivalent(input, "es2019");
    assert!(output.contains("._named_regexp("));

    let input = r#"console.log(/\k<\u{78}>(?<x>a)/.test("a"))"#;
    let output = equivalent(input, "es2019");
    assert!(output.contains("._named_regexp("));

    let input = r#"console.log(/(?<\u0078>a)\k<x>/.test("aa"))"#;
    let output = equivalent(input, "es2018");
    assert!(!output.contains("new RegExp("));

    let input = r#"const re = /\k<\u{78}>(?<=a)/"#;
    let output = transform(input, json!({"target":"es2018"}));
    assert!(!output.contains("new RegExp("));

    let input = r#"console.log(/(?i:abc)/.test("ABC"))"#;
    let output = transform(input, json!({"target":"es2025"}));
    assert!(!output.contains("new RegExp("));

    let input = "const re = /abc/uy";
    let output = transform(input, json!({"target":"es2015"}));
    assert!(!output.contains("new RegExp("));

    let options = json!({"features":{"unicode-regex":false,"sticky-regex":true}});
    let output = transform(input, options);
    assert!(output.contains("new RegExp("));
}

#[test]
fn async_functions() {
    let input = "async function f() {} try { new f() } catch (e) { console.log(e.name) }";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("async function"));

    let input = "async function read(x, y = 1, z) { await 0; return [this.id, x, y, z, arguments.length] } read.call({id: 1}, 2).then(v => console.log(read.length, v))";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("async function"));
    assert!(!output.contains("await "));

    let input = "async function bad({x}) { return x } try { bad(null).catch(e => console.log('rejected', e.name)) } catch (e) { console.log('thrown', e.name) }";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("async function"));

    let input = "async function f() { try { await Promise.reject(1) } catch (x) { console.log(x); return await 2 } finally { console.log('end') } } f().then(console.log)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("await "));

    let input = "async function f(input) { const {x, ...rest} = await input; return rest?.y ?? x } f({x:1,y:2}).then(console.log)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("...rest"));
    assert!(!output.contains("??"));

    let input = "const f = async x => await x";
    let output = transform(input, json!({"target": "es2017"}));
    assert!(output.contains("async"));
}

#[test]
fn async_arrow() {
    let input = "async function outer(x) { return (async () => [this.id, arguments[0]])() } outer.call({id: 1}, 2).then(console.log, e => console.log(e.name))";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("async function"));

    let input = "function f(x) { return async (a, b = 3) => [await a, b, arguments[0], this.v] } const fn = f.call({v: 4}, 1); fn(2).then(v => console.log(fn.length, v))";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("await "));

    let input = "function F() { const f = async () => { await 0; return (() => [new.target === F, this instanceof F])() }; f().then(console.log) } new F()";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("await "));

    let input = "class A {} class B extends A { constructor() { const read = async () => { await 0; return this instanceof B }; read().then(console.log); super(); } } new B()";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("await "));

    let input = "const f = async () => { function g(x) { return [this.x, arguments[0]] } return g.call({x: 1}, await 2) }; f().then(console.log)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("await "));
}

#[test]
fn async_method() {
    let input = r#"
        class A {
            get value() { console.log("read", this.x); return this.x }
            set value(v) { console.log("write", v); this.x = v }
            add(n) { return this.x + n }
        }
        class B extends A {
            async f(key) {
                this.x = 2;
                super[key] **= await 2;
                return super.add(await super.value);
            }
        }
        new B().f("value").then(console.log);"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("await "));
    assert!(!output.contains("**"));

    let input = "const o = {__proto__: {get() {return this.x}}, x: 4, async f() { return (async () => super.get?.())() }}; o.f().then(console.log)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("?."));
}

#[test]
fn async_generators() {
    let input = r#"
        async function* stream(x) {
            try {
                const v = yield await x;
                yield Promise.resolve(v);
                return 3;
            } finally { await 0; console.log("finished") }
        }
        const it = stream(1);
        Promise.all([it.next(), it.next(2), it.next()]).then(console.log);"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("async function"));
    assert!(!output.contains("await "));

    let input =
        "async function* f({x}) { yield x } try { f(null) } catch (e) { console.log(e.name) }";
    let output = equivalent(input, "es2017");
    assert!(!output.contains("async function"));

    let input = "async function* f() { try { return Promise.reject(1) } catch (e) { yield e } } f().next().then(console.log, console.log)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("async function"));

    let input = "async function* f() { try { yield Promise.reject(1) } catch (e) { yield e } } f().next().then(console.log)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("async function"));

    let input = r#"
        async function* inner() { yield 1; return 2 }
        async function* outer() { yield* [Promise.resolve(0)]; return yield* inner() }
        const it = outer();
        Promise.all([it.next(), it.next(), it.next()]).then(console.log);"#;
    let output = equivalent(input, "es2017");
    assert!(!output.contains("async function"));

    let input = r#"
        const pending = Promise.resolve(3);
        const source = {
            [Symbol.asyncIterator]() { return this },
            next() { return Promise.resolve({ value: pending, done: false }) }
        };
        async function* stream() { yield* source }
        stream().next().then(step => console.log(step.value === pending, step.done));"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("async function"));

    let input = r#"
        async function* f() { try { yield 1; } finally { await 0; console.log("closed") } }
        async function* g() { yield* f() }
        const it = g();
        Promise.all([it.next(), it.return(42), it.next()]).then(console.log);"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("async function"));

    let input = "async function* f() { yield await 1 }";
    let output = transform(input, json!({"features":{"async-to-generator":true}}));
    assert!(output.contains("async function*"));

    let input = "async function f() { return await 1 }";
    let output = transform(
        input,
        json!({"features":{"async-generator-functions":true}}),
    );
    assert!(output.contains("async function"));
}

#[test]
fn for_await() {
    let input = r#"
        async function run() {
            const items = [];
            outer: inner: for await (const x of [1, Promise.resolve(2), 3]) {
                if (x === 2) continue outer;
                items.push(() => x);
                if (x === 3) break inner;
            }
            return items.map(f => f());
        }
        run().then(console.log);"#;
    for target in ["es2015", "es2017"] {
        let output = equivalent(input, target);
        assert!(!output.contains("for await"));
        assert_eq!(output.contains("async function"), target == "es2017");
    }
    let output = transform(input, json!({"target":"es2018"}));
    assert!(output.contains("for await"));

    let input = r#"
        async function* stream() {
            for await (const {x, ...rest} of [{x:1,y:2}]) yield rest;
        }
        stream().next().then(console.log);"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("for await"));
    assert!(!output.contains("...rest"));

    let input = "async function run() { let x; for await (x of [1,2]) { let x = 0; console.log(x) } console.log(x) } run()";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("for await"));

    let input = "async function run() { for await (const x of [Promise.resolve(1)]) return x } run().then(console.log)";
    let output = transform(input, json!({"features":{"async-to-generator": true}}));
    assert!(!output.contains("for await"));
    assert_eq!(execute(&output), execute(input));
}

#[test]
fn for_await_close() {
    let input = r#"
        const log = [];
        const value = Promise.resolve(1);
        Object.defineProperty(value, "constructor", { get() { throw "resolve" } });
        const source = {
            [Symbol.iterator]() { return this },
            next() { return { value } },
            return() { log.push("close"); throw "close" }
        };
        async function run() { for await (const x of source) log.push(x) }
        run().catch(reason => console.log(log, reason));
        log.push("sync");"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("for await"));

    let input = r#"
        async function run(exit) {
            const iter = {
                [Symbol.asyncIterator]() { return this },
                next() { return { value: 1 } },
                return() { console.log("close", exit); return Promise.reject("failure") }
            };
            try {
                for await (const x of iter) {
                    if (exit === "throw") throw "body";
                    if (exit === "break") break;
                    return x;
                }
            } catch (e) { console.log(exit, e) }
        }
        run("throw").then(() => run("break")).then(() => run("return"));"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("for await"));

    let input = r#"
        async function run() {
            const iter = {
                [Symbol.asyncIterator]() { return this },
                next() { return { get value() { throw "read" } } },
                return() { console.log("close"); return {} }
            };
            for await (const x of iter) console.log(x);
        }
        run().catch(console.log);"#;
    let output = equivalent(input, "es2017");
    assert!(!output.contains("for await"));

    let input = r#"
        async function* inner() { try { yield 1 } finally { console.log("close") } }
        async function* outer() { for await (const x of inner()) yield x }
        const it = outer();
        Promise.all([it.next(), it.return(42)]).then(console.log);"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("for await"));
}

#[test]
fn for_await_bindings() {
    let input = "const x = 1; async function f() { for await (const x of [x]) console.log(x) } f().catch(e => console.log(e.name))";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("for await"));

    let input = r#"
        const x = "outer";
        async function f() {
            let read;
            for await (const {x, ...rest} of (read = () => x, [{x: 1}])) console.log(x);
            return read();
        }
        f().then(console.log, e => console.log(e.name));"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("for await"));

    let input = r#"async function f() { for await (const x of [eval("x")]) console.log(x) } f().catch(e => console.log(e.name))"#;
    let output = equivalent(input, "es2017");
    assert!(!output.contains("for await"));
}

#[test]
fn explicit_resource_management() {
    let input = "function run() { using a = { [Symbol.dispose]() { console.log('a') } }, b = { [Symbol.dispose]() { console.log('b') } }; return 'done' } console.log(run())";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("using a"));

    let input = "function run() { try { using a = { [Symbol.dispose]() { throw 'cleanup' } }; using b = 1 } catch (e) { console.log(e.name, e.error, e.suppressed.name) } } run()";
    equivalent(input, "es2026");

    let input = "function run() { using C = class { static [Symbol.dispose]() { console.log(this.name) } }; console.log(C.name) } run()";
    equivalent(input, "es2015");

    let input = "class C { static { using f = { [Symbol.dispose]() { console.log('done') } }; console.log('body') } }";
    equivalent(input, "es2015");

    let input = "const read = () => handle.value; using handle = { value: 1, [Symbol.dispose]() { console.log('closed') } }; export const value = read(); console.log(value)";
    equivalent(input, "es2015");

    let input = "using resource = { value: 1, [Symbol.dispose]() { console.log('closed') } }; export default class { static { console.log(this.name, resource.value) } }";
    equivalent(input, "es2015");
}

#[test]
fn async_disposal() {
    let input = "async function run() { await using f = await Promise.resolve({ [Symbol.asyncDispose]() { console.log('closed') } }); return 'done' } run().then(console.log)";
    let output = equivalent(input, "es2015");
    assert!(!output.contains("await using"));

    let input = "async function run() { try { using a = { [Symbol.dispose]() { throw 'first' } }; await using b = { [Symbol.asyncDispose]() { return Promise.reject('second') } }; throw 1 } catch (e) { console.log(e.name, e.error, e.suppressed.error, e.suppressed.suppressed) } } run()";
    equivalent(input, "es2015");

    let input = "async function run() { await using a = { [Symbol.dispose]() { console.log('close'); return { then() { console.log('then') } } } } } run().then(() => console.log('done'))";
    equivalent(input, "es2017");

    let input = "async function* items() { await using a = { async [Symbol.asyncDispose]() { console.log('closed') } }; yield 1 } (async () => { for await (const item of items()) { console.log(item); break } })()";
    equivalent(input, "es2015");

    let input = "async function run() { await using f = { [Symbol.dispose]() { console.log('closed') } } } run()";
    let output = transform(input, json!({"features":{"async-to-generator":true}}));
    assert_eq!(execute(&output).trim(), "closed");

    let input = "await using handle = { value: 1, async [Symbol.asyncDispose]() { this.value++ } }; export { handle }";
    let output = systemjs(input);
    assert_eq!(
        run_systemjs(&output, "", "console.log(result.handle.value)"),
        "2"
    );
}

#[test]
fn loop_disposal() {
    let input = "for (using r of [1, 2].map(x => ({ x, [Symbol.dispose]() { console.log(this.x) } }))) { console.log(r.x); if (r.x === 1) continue; break }";
    equivalent(input, "es2015");

    let input = "async function run() { for await (await using r of [{ [Symbol.asyncDispose]() { console.log('closed') } }]) { console.log('open') } } run()";
    equivalent(input, "es2015");

    // A classic loop has one resource for the entire loop, even across a labelled continue.
    let input = "let i = 0; outer: for (using r = { [Symbol.dispose]() { console.log('closed') } }; i < 2; i++) { console.log(i); continue outer }";
    let output = transform(input, json!({"target":"es2015"}));
    assert_eq!(execute(&output).trim(), "0\n1\nclosed");
}

fn check_brands(source: &str) -> String {
    let output = transform(
        source,
        json!({"features": {"private-property-in-object": true}}),
    );
    assert_eq!(execute(&output), execute(source), "{output}");
    output
}

#[test]
fn private_in_object() {
    let input = r#"
        class C {
            first = [#x in this, #m in this, #getter in this];
            #x = console.log(#x in this);
            #m() {}
            get #getter() { throw "unreachable" }
            static test(o) { return #x in o }
        }
        const c = new C();
        console.log(c.first, C.test(c), C.test({}), C.test(new Proxy(c, {})));
        try { C.test(42) } catch (error) { console.log(error.name) }"#;
    let output = check_brands(input);
    assert!(!output.contains("#x in"));
    assert!(output.contains("#x ="));
    assert!(output.contains("#m()"));

    let input = r#"
        const C = class {
            static first = [this.name, #f in this, #m in this];
            static #f = () => 1;
            static #m() {}
            static test(o) { return [#f in o, #m in o, C.#f.name] }
        };
        class D extends C {}
        console.log(C.first, C.test(C), C.test(D));"#;
    let output = check_brands(input);
    assert!(!output.contains("#f in"));

    let input = r#"
        const classes = [];
        for (let i=0; i<2; i++) classes.push(class { #x; has(o) { return #x in o } });
        const [A,B] = classes;
        console.log(new A().has(new B()), new B().has(new B()));"#;
    let output = check_brands(input);
    assert!(!output.contains("#x in"));

    let input = r#"
        class Outer {
            #x;
            test(o) {
                class Inner { static check(o) { return #x in o } }
                class Shadow { #x; static check(o) { return #x in o } }
                return [Inner.check(this), Shadow.check(this), Shadow.check(new Shadow())];
            }
        }
        console.log(new Outer().test());"#;
    let output = check_brands(input);
    assert!(!output.contains("#x in"));

    let input = "class C { #x; get() {return this.#x} }";
    let output = check_brands(input);
    assert!(!output.contains("helpers"));
}

fn lower_fields(source: &str) -> String {
    let output = equivalent(source, "es2015");
    assert!(!output.contains(".#"), "{output}");
    assert!(!output.contains("static {"), "{output}");
    output
}

#[test]
fn class_fields() {
    let input = "class A { x = 1; y; z = new.target; f = () => this.x } const a = new A(); console.log(a.z, a.f(), a.f.name, Object.keys(a))";
    let output = lower_fields(input);
    assert!(!output.contains("_class_fields"));

    let input = r#"
        class A { constructor(n) { this.n = n } get value() { return this.n } set x(v) { console.log('setter') } }
        class B extends A { x = super.value; y = this.x + 1 }
        const b = new B(2);
        console.log(b.x, b.y, Object.hasOwn(b, "x"));"#;
    let output = lower_fields(input);
    assert!(output.contains("_define_property"));

    let input = r#"
        const x = "outer";
        class A { constructor(v) { this.v = v } }
        class B extends A {
            field = [this.v, x, new.target];
            constructor(flag, x) {
                const result = flag ? super(1) : (() => super(2))();
                console.log(result === this, this.field, x);
            }
        }
        new B(false, "inner");
        new B(true, "inner");"#;
    lower_fields(input);

    let input = r#"
        class A { static get value() { return this.n } }
        class B extends A {
            static n = 1;
            static first = [super.value, this === B, Object.getOwnPropertySymbols(this).length];
            static { this.n++; var value = this.n; console.log(value) }
            static second = super.value;
            static { var value; console.log(this.first, value, this.second) }
        }"#;
    lower_fields(input);

    let input = r#"
        const key = k => ({ [Symbol.toPrimitive]() { console.log("key", k); return k } });
        class B extends (console.log("base"), Object) {
            [key("x")] = (console.log("instance"), 1);
            [key("m")]() {}
            static [key("y")] = (console.log("static"), 2);
            static { console.log(this.y) }
            [key("z")] = () => 3;
        }
        console.log(new B().x, new B().z.name);"#;
    lower_fields(input);

    let input = "const A = class { static { console.log(this.name); Object.freeze(this) } }; console.log(A.name)";
    lower_fields(input);

    let input = "class A { x = 1; static y = 2 }";
    let output = transform(input, json!({"target":"es2022"}));
    assert!(output.contains("static y = 2"));
    assert!(!output.contains("helpers"));
}

#[test]
fn class_fields_private() {
    let input = r#"
        class Counter {
            first = [#inc in this, #x in this];
            #x = 0;
            #inc(n) { return this.#x += n }
            get #v() { console.log("get"); return this.#x }
            set #v(x) { console.log("set"); this.#x = x }
            test() {
                this.#inc(2);
                this.#v **= 3;
                console.log(this.first, this.#v++, this.#x, this.#inc.name);
                this.#v ||= 1;
                ({x: this.#v} = {x: 42});
                return this.#x;
            }
        }
        console.log(new Counter().test());"#;
    let output = lower_fields(input);
    assert!(!output.contains("**"));
    assert!(!output.contains("||="));

    let options =
        json!({"features":{"logical-assignment-operators":true,"exponentiation-operator":true}});
    let output = transform(input, options);
    assert!(output.contains("this.#v"));
    assert!(!output.contains("||="));
    assert!(!output.contains("**"));
    assert_eq!(execute(&output), execute(input));

    let input = r#"
        class A {
            static #n = 1;
            static #fn() { return this.#n }
            static { console.log(#fn in this, this.#fn()); this.#n++ }
            static read(obj) { return obj.#fn() }
            static has(obj) { return #n in obj }
        }
        class B extends A {}
        console.log(A.read(A), A.has(B));
        try { A.read(B) } catch (e) { console.log(e.name) }"#;
    lower_fields(input);

    let input = r#"
        class A {
            #x = 1;
            #fn() { return this.#x }
            static test(o) { return [o?.#x, o?.#fn(), o?.#fn?.(), o?.self?.#fn()] }
            static call(o) { return (o?.#fn)() }
        }
        const a = new A();
        a.self = a;
        console.log(A.test(null), A.test(a), A.call(a));"#;
    let output = lower_fields(input);
    assert!(!output.contains("?."));

    let input = r#"
        class A {
            #x = 0;
            static write(o) { o.#x = console.log("rhs") }
            static checked(o) { return #x in o }
        }
        try { A.write({}) } catch(e) { console.log(e.name) }
        try { A.checked(1) } catch(e) { console.log(e.name) }"#;
    lower_fields(input);

    let input = r#"
        class A {
            #x = 42;
            read() {
                class B { read(o) { return o.#x } }
                class C { #x = 1; read() { return this.#x } }
                return [new B().read(this), new C().read()];
            }
        }
        console.log(new A().read());"#;
    lower_fields(input);

    let input = r#"
        const list = [];
        for (const n of [1,2]) list.push(class { #x = n; read() {return this.#x} has(o){return #x in o} });
        const [a,b] = list.map(C => new C());
        console.log(a.read(), b.read(), a.has(b));"#;
    lower_fields(input);

    let input = r#"
        class Base { constructor(o) { return o } }
        class Derived extends Base { #x = 1; static has(o) { return #x in o } }
        const o = {};
        new Derived(o);
        console.log(Derived.has(o));
        try { new Derived(o) } catch (e) {console.log(e.name)}"#;
    lower_fields(input);
}

#[test]
fn class_fields_assumptions() {
    let input = r#"
        class A { set field(value) { console.log(value) } }
        class B extends A { field = 42 }
        new B();"#;
    let output = transform(
        input,
        json!({"target":"es2015","assumptions":{"setPublicClassFields":true}}),
    );
    assert_eq!(execute(&output).trim(), "42");

    let input = "class A { #x = 1; get() { return this.#x } } const a = new A(); console.log(a.get(), Object.getOwnPropertyNames(a).length, Object.getOwnPropertySymbols(a).length)";
    let output = transform(
        input,
        json!({"target":"es2015","assumptions":{"privateFieldsAsProperties":true}}),
    );
    assert_eq!(execute(&output).trim(), "1 1 0");

    let output = transform(
        input,
        json!({"target":"es2015","assumptions":{"privateFieldsAsSymbols":true}}),
    );
    assert_eq!(execute(&output).trim(), "1 0 1");

    let options = json!({"transformer":{"target":"es2015","assumptions":{"privateFieldsAsProperties":true,"privateFieldsAsSymbols":true}}});
    let result = transform_js_v2(input, serde_json::from_value(options.clone()).unwrap()).unwrap();
    assert!(!result.diagnostics.is_empty());

    let output = compile("class C { x = 1 }", options);
    assert!(!output.contains("_class_fields"));
}

#[test]
fn class_fields_bindings() {
    let input = "try { const read = () => C; class C { static x = read() } } catch (e) { console.log(e.name) }";
    lower_fields(input);

    let input = "class C { static self = () => C } const original = C; C = null; console.log(original.self() === original)";
    lower_fields(input);

    let input =
        "export default class Example { static value = this.name } console.log(Example.value)";
    let output = lower_fields(input);
    assert!(output.contains("Example as default"));

    let input = "export default class { static { console.log(this.name) } }";
    lower_fields(input);

    let options =
        json!({"filename":"input.mts","transformer":{"target":"es2015","typescript":false}});
    let input = "abstract class Base { static value = 1 } console.log(Base.value)";
    let output = compile(input, options.clone());
    assert_eq!(execute(&output), "1\n");

    let input = "declare class Base { value: number }";
    let output = compile(input, options);
    assert!(output.contains("declare class Base"));
    assert!(!output.contains("constructor"));

    let input = "try { class A { [A.name] = 1 } } catch (e) { console.log(e.name) }";
    lower_fields(input);

    let input =
        "const C = class { static name() { return 42 } static n = this.name() }; console.log(C.n)";
    lower_fields(input);
}

#[test]
fn class_parameter_properties() {
    let lowered = json!({"filename":"input.mts","transformer":{"target":"es2015"}});
    let source = "class C { constructor(public x: number) {} } console.log(new C(42).x)";
    let output = compile(source, lowered.clone());
    assert_eq!(execute(&output).trim(), "42");

    let source = "class C { value = this.x; constructor(public x: number) {} } const c = new C(42); console.log(c.x, c.value)";
    let native = json!({"filename":"input.mts","transformer":{"target":"es2022"}});
    let output = compile(source, native);
    assert_eq!(execute(&output).trim(), "42 undefined");

    let output = compile(source, lowered.clone());
    assert_eq!(execute(&output).trim(), "42 42");

    let assignment = json!({"filename":"input.mts","transformer":{"target":"es2022","assumptions":{"setPublicClassFields":true}}});
    let output = compile(source, assignment.clone());
    assert_eq!(execute(&output).trim(), "42 42");

    let input = r#"
        class Base { constructor(v) {this.v = v} }
        class C extends Base {
            value = this.x + this.y;
            constructor(public x: number, readonly y = 2) {
                const start = (x: number) => super(x);
                if (x) start(10); else super(20);
            }
        }
        const a = new C(1), b = new C(0);
        console.log(a.value, b.value, a.v, b.v);"#;
    for config in [lowered, assignment] {
        let output = compile(input, config);
        assert_eq!(execute(&output).trim(), "3 2 10 20");
    }
}

fn decorators(source: &str) -> String {
    let config = json!({"target":"es2015", "decorators":{"version":"2023-11"}});
    transform(source, config)
}

#[test]
fn decorator_initializers() {
    let source = r##"
        const log = [];
        function d(name) {
          log.push("eval " + name);
          return (value, context) => {
            log.push("apply " + name);
            context.addInitializer(() => log.push("init " + name));
            if (context.kind === "field") return n => (log.push("field " + name), n + 1);
          };
        }
        @d("C")
        class C extends (log.push("base"), Object) {
          @d("x") [ (log.push("key"), "x") ] = 1;
          @d("m") m() {}
          @d("s") static s = 2;
          @d("f") static f() {}
          static { log.push("block") }
        }
        console.log(new C().x, C.s, log.join(","));"##;
    let output = decorators(source);
    assert_eq!(
        execute(&output).trim(),
        "2 3 eval C,base,eval x,key,eval m,eval s,eval f,apply f,apply m,apply s,apply x,apply C,init f,field s,init s,block,init C,init m,field x,init x"
    );

    let source = r##"
        const config = { n: 2, dec(method, context) {
          const n = this.n;
          context.addInitializer(function () { this.offset = 3 });
          return function (x) { return method.call(this, x) * n };
        }};
        class C { @config.dec method(n) { return n + this.offset } }
        console.log(new C().method(1));"##;
    let output = decorators(source);
    assert_eq!(execute(&output).trim(), "8");

    let source = r##"
        function a(_,ctx) { return x => x + 1 }
        function b(_,ctx) { return x => x * 2 }
        class C { @a @b value = 2 }
        console.log(new C().value);"##;
    let output = decorators(source);
    assert_eq!(execute(&output).trim(), "6");

    let source = r##"
        let access;
        function dec(pair, context) {
          access = context.access;
          return {
            init(x) { return x + 1 },
            get() { return pair.get.call(this) * 2 },
            set(v) { pair.set.call(this, v + 1) }
          };
        }
        class C { @dec accessor #x = 2; get() { return this.#x } }
        const c = new C();
        console.log(c.get(), access.get(c), access.has({}), access.has(c));
        access.set(c, 3); console.log(c.get());"##;
    let output = decorators(source);
    assert_eq!(execute(&output).trim(), "6 6 false true\n8");
}

#[test]
fn decorator_context() {
    let source = r##"
        function decorate(fn, context) {
          context.addInitializer(function () { console.log(context.name, context.private, context.access.has(this)) });
          return function () { return fn.call(this) + 1 };
        }
        class C { @decorate #f() {return 1} read() { return this.#f() } }
        console.log(new C().read());"##;
    let output = decorators(source);
    assert_eq!(execute(&output).trim(), "#f true true\n2");

    let source = r##"
        let saved;
        function replace(value, context) {
          saved = context.addInitializer;
          context.addInitializer(function () { console.log(this.name, this.n) });
          return class Wrapper extends value {};
        }
        @replace class C { static n = 1; static { console.log(this.name) } }
        console.log(C.name, C.n);
        try { saved(() => {}) } catch(e) { console.log(e.name) }"##;
    let output = decorators(source);
    assert_eq!(
        execute(&output).trim(),
        "Wrapper\nWrapper 1\nWrapper 1\nTypeError"
    );

    let source = r##"
        function mark(_, context) { context.metadata[context.name] = "ok" }
        class A { @mark x = 1 }
        class B extends A { @mark y = 2 }
        const key = Symbol.metadata || Symbol.for("Symbol.metadata");
        console.log(B[key].x, B[key].y, Object.getPrototypeOf(B[key]) === A[key]);"##;
    let output = decorators(source);
    assert_eq!(execute(&output).trim(), "ok ok true");
}

#[test]
fn decorator_evaluation() {
    let source = r##"
        function dec(value, context) { console.log(context.name) }
        const key = () => Symbol("key");
        class C { static [key()] = @dec class {} }
        const obj = { [key()]: @dec class {} };"##;
    let output = decorators(source);
    assert_eq!(execute(&output).trim(), "[key]\n[key]");

    let source = r##"
        class Base { static f() { return this.name } }
        class Other extends Base {}
        let original;
        function replace(value) { original = value; return Other }
        @replace class C {
          static x = new C();
          static #f() { return super.f() }
          static nameOf() { return C.#f() }
        }
        C = null;
        console.log(Other.x instanceof Other, original.nameOf());"##;
    let output = decorators(source);
    assert_eq!(execute(&output).trim(), "true Other");

    let source = r##"
        function* make() {
          const C = class { @(yield 1, () => {}) [(yield 2, 'x')] = 5 };
          yield new C().x;
        }
        console.log([...make()].join(","));"##;
    let output = decorators(source);
    assert_eq!(execute(&output).trim(), "1,2,5");

    let source = r##"
        async function make() {
          const C = class { @(await Promise.resolve(() => {})) [await Promise.resolve('x')] = 6 };
          return new C().x;
        }
        make().then(console.log);"##;
    let output = decorators(source);
    assert_eq!(execute(&output).trim(), "6");

    let source = r##"
        class C {
          static accessor x = 1;
          static get() { return this.x }
        }
        class D extends C {}
        D.x++;
        console.log(C.x, D.get());"##;
    let output = decorators(source);
    assert_eq!(execute(&output).trim(), "2 2");

    let source = r##"
        const keep = (_, { addInitializer }) => addInitializer(function () { this.calls = 1 });
        class A { constructor(n) { this.n = n } }
        class B extends A {
          @keep method() {}
          constructor() { new (class { [super(4).n] = 3 })() }
        }
        console.log(new B().calls);"##;
    let output = decorators(source);
    assert_eq!(execute(&output).trim(), "1");
}

fn legacy(source: &str, metadata: bool) -> String {
    let config =
        json!({"target": "es2015", "decorators": {"version": "legacy", "metadata": metadata}});
    compile(
        source,
        json!({"filename": "input.mts", "transformer": config}),
    )
}

fn legacy_members(source: &str) -> String {
    legacy(source, false)
}

fn design_types(source: &str) -> String {
    legacy(source, true)
}

#[test]
fn legacy_decorators() {
    let source = r##"
        const log = [];
        function make(n) {
          log.push("eval " + n);
          return (target, key, descriptor) => { log.push("apply " + n) };
        }
        @make("class")
        class C {
          @make("static") static value = (log.push("init"), 1);
          @make("instance") [(log.push("key"), "m")]() {}
          static { log.push("block") }
        }
        console.log(log.join(","));"##;
    let output = legacy_members(source);
    assert_eq!(
        execute(&output).trim(),
        "key,init,block,eval instance,apply instance,eval static,apply static,eval class,apply class"
    );

    let source = r##"
        function param(owner, key, i) { console.log(key, i) }
        class C {
          constructor(@param public value: number) {}
          f(@param a: number, @param b: string) { return this.value + a }
        }
        console.log(new C(3).f(4, ""));"##;
    let output = legacy_members(source);
    assert_eq!(execute(&output).trim(), "f 1\nf 0\nundefined 0\n7");

    let source = r##"
        function log(_, key, desc) {
          const original = desc.value;
          return { ...desc, value() { return original.call(this) * 2 } };
        }
        const key = Symbol("m");
        class C { value = 3; @log [key]() { return this.value } }
        console.log(new C()[key]());"##;
    let output = legacy_members(source);
    assert_eq!(execute(&output).trim(), "6");

    let source = r##"
        function subclass(C) { return class Wrapper extends C {} }
        @subclass class C { static getSelf() { return C } static first = C }
        console.log(C.name, C.getSelf() === C, C.first === C);"##;
    let output = legacy_members(source);
    assert_eq!(execute(&output).trim(), "Wrapper true false");

    let source = r##"
        function dec(_, key) { console.log(key) }
        abstract class Test { @dec declare value: number; @dec abstract other: string; }
        console.log(Object.keys(new Test()).length);"##;
    let output = legacy_members(source);
    assert_eq!(execute(&output).trim(), "value\nother\n0");

    let source = r##"
        function* make() {
          @(yield "class")
          class C { @(yield "member") m() {} static x = (console.log("init"), 1) }
          return C.x;
        }
        const g = make();
        console.log(g.next().value);
        console.log(g.next((_, key) => {console.log(key)}).value);
        console.log(g.next(C => class extends C {static x = 2}).value);"##;
    let output = legacy_members(source);
    assert_eq!(execute(&output).trim(), "init\nmember\nm\nclass\n2");

    let source = "async function f(dec) { @(await dec) class C {} return C.name } f(Promise.resolve(C => class D extends C {})).then(console.log)";
    let output = legacy_members(source);
    assert_eq!(execute(&output).trim(), "D");

    let source =
        "function dec(original) { return C => { console.log(C === original) } } @dec(C) class C {}";
    let output = legacy_members(source);
    assert_eq!(execute(&output).trim(), "true");
}

#[test]
fn decorator_metadata() {
    let source = r##"
        Reflect.metadata = (name, value) => (target, key) => {
          const type = item => item?.name ?? "-";
          console.log(key ?? "class", name, Array.isArray(value) ? value.map(type).join(",") : type(value));
        };
        const dec = () => {};
        class Dependency {}
        @dec class C {
          constructor(@dec public dep: Dependency) {}
          @dec name: string;
          @dec async work(@dec n: number, labels: string[]): Promise<string> { return "ok" }
        }"##;
    let output = design_types(source);
    assert_eq!(
        execute(&output).trim(),
        "name design:type String\nwork design:returntype Promise\nwork design:paramtypes Number,Array\nwork design:type Function\nclass design:paramtypes Dependency\nclass design:type Function"
    );

    let source = r##"
        Reflect.metadata = (name, type) => () => { if (name === "design:paramtypes") console.log(type.map(t => t?.name).join(",")) };
        enum X { x = 1 }
        enum Y { y = "a" }
        enum Z { x = 1, y = "a" }
        const NS = { C: class Nested {} };
        class C { @(() => {}) f(x: X, y: Y, z: Z, m: NS.C, a: never | string, b: "a" | "b", c: number | string, d: Missing, e: C) {} }"##;
    let output = design_types(source);
    assert_eq!(
        execute(&output).trim(),
        "Number,String,Object,Nested,String,String,Object,Object,Object"
    );

    let source = r##"
        Reflect.metadata = (k,v) => () => { if (k === 'design:type') console.log(v.name) }
        const props = () => {};
        class C { @props declare value: number; @props title!: string; }
        console.log(Object.keys(new C()).join(","))"##;
    let output = design_types(source);
    assert_eq!(execute(&output).trim(), "Number\nString\ntitle");
}

#[test]
fn decorator_imports() {
    let source = "import { Service, type Options, Unused } from 'deps'; import type { Port } from 'types'; @dec class C { constructor(a: Service, opts: Options, port: Port) {} }";
    let output = design_types(source);
    assert!(output.contains("import { Service }"));
    assert!(!output.contains("Unused"));
    assert!(!output.contains("Options"));
    assert!(!output.contains("Port"));

    let output = legacy_members(source);
    assert!(!output.contains("Service"));
    assert!(!output.contains("metadata"));
}

fn commonjs(input: &str) -> String {
    transform(input, json!({"module":"commonjs", "target":"es2015"}))
}

fn run_commonjs(output: &str, setup: &str, check: &str) -> String {
    let code = serde_json::to_string(output).unwrap();
    let script = format!(
        r#"
        import * as helpers from "@swc-next/helpers";
        const modules = {{ "@swc-next/helpers": helpers }};
        const calls = [];
        function load(source) {{
            calls.push(source);
            if (!(source in modules)) throw new Error(source);
            return modules[source];
        }}
        function run(code) {{
            const module = {{ exports: {{}} }};
            const wrapper = Function("exports", "require", "module", "__filename", "__dirname", code);
            wrapper.call(module.exports, module.exports, load, module, "/src/file.js", "/src");
            return module.exports;
        }}
        {setup}
        const result = run({code});
        {check}"#
    );
    execute(&script).trim().to_owned()
}

#[test]
fn commonjs_bindings() {
    let input = "export const Object = 7; export const data = { Object }";
    let output = commonjs(input);
    let logs = run_commonjs(
        &output,
        "",
        "console.log(result.Object, result.data.Object)",
    );
    assert_eq!(logs, "7 7");

    let dependency = commonjs(
        "export let n = 0; export function inc() { n++ } export function check() { return this === undefined }",
    );
    let setup = format!("modules.counter = run({});", json!(dependency));
    let input = "import { n, inc, check } from 'counter'; export { n }; export function next() { inc(); return [n, check(), check?.(), check`tag`] }";
    let output = commonjs(input);
    let logs = run_commonjs(
        &output,
        &setup,
        "console.log(result.n, result.next().join(','), result.n, calls.length)",
    );
    assert_eq!(logs, "0 1,true,true,true 1 1");

    let input = "export { n as value }; import { n } from 'counter'; export const obj = { n }; export function f(n){ return { n } }";
    let output = commonjs(input);
    let logs = run_commonjs(
        &output,
        &setup,
        "modules.counter.inc();console.log(result.value, result.obj.n, result.f(8).n)",
    );
    assert_eq!(logs, "1 0 8");

    let input = "import {read} from 'dep'; export const value = (read as any)()";
    let output = tsx(input, json!({"typescript":false, "module":"commonjs"}));
    let output = tsx(&output, json!({}));
    let setup = "modules.dep = {read:function(){return this === undefined}}";
    let check = "console.log(result.value)";
    assert_eq!(run_commonjs(&output, setup, check), "true");

    let input = "import {read} from 'dep'; export const result = read?.()";
    let setup = "let n = 0; modules.dep = { get read() { n++; return function () { return this === undefined } } }";
    let output = commonjs(input);
    let logs = run_commonjs(&output, setup, "console.log(result.result, n)");
    assert_eq!(logs, "true 1");

    let input = "export const exports = 1, module = 2, require = 3; export const obj = { exports, module, require };";
    let output = commonjs(input);
    let logs = run_commonjs(
        &output,
        "",
        "console.log(result.exports, result.module, result.require, Object.keys(result.obj).join(','))",
    );
    assert_eq!(logs, "1 2 3 exports,module,require");

    let input =
        "export const top = () => this; export class C { self = this; method() { return this } }";
    let output = commonjs(input);
    let logs = run_commonjs(
        &output,
        "",
        "const c = new result.C(); console.log(result.top() === undefined, c.self === c, c.method() === c)",
    );
    assert_eq!(logs, "true true true");
}

fn lower_preserved_jsx(input: &str, module: impl Into<Value>) -> String {
    let output = tsx(input, json!({"jsx":false, "module":module.into()}));
    tsx(&output, json!({"jsx":{"runtime":"classic"}}))
}

fn run_module(format: &str, output: &str, setup: &str, check: &str) -> String {
    match format {
        "commonjs" => run_commonjs(output, setup, check),
        "amd" | "umd" => run_amd(output, setup, check),
        "systemjs" => run_systemjs(output, setup, check),
        _ => unreachable!(),
    }
}

#[test]
fn module_default_exports() {
    for format in ["commonjs", "amd", "umd", "systemjs"] {
        let options = json!({"module":format, "target":"esnext"});

        let input = "export default class { static label = this.name }";
        let output = transform(input, options.clone());
        let check = "console.log(result.default.name, result.default.label)";
        assert_eq!(run_module(format, &output, "", check), "default default");

        let input = "export default () => 1";
        let output = transform(input, options);
        let check = "console.log(result.default.name)";
        assert_eq!(run_module(format, &output, "", check), "default");
    }
}

#[test]
fn module_jsx() {
    let input = "/** @jsx h @jsxFrag Frag */\nimport {h, Frag, Panel as P} from 'ui'; export const view = () => <><P><P.Title /></P></>";
    let setup = "modules.ui = { h(t, p, c) {return t.name + (c || '')}, Frag:{name:'F'}, Panel:{name:'A',Title:{name:'B'}} }";
    let check = "console.log(result.view()); modules.ui.Panel = {name:'C', Title:{name:'D'}}; console.log(result.view())";
    for format in ["commonjs", "amd", "umd", "systemjs"] {
        let output = lower_preserved_jsx(input, format);
        let logs = run_module(format, &output, setup, check);
        assert_eq!(logs, "FAB\nFCD");
    }

    let input = "import React from 'react'; import * as ui from 'ui'; export const view = Card => <ui.Row><Card /></ui.Row>";
    let output = lower_preserved_jsx(input, "commonjs");
    let setup =
        "modules.react = {createElement:(t, p, c) => t + (c || '')}; modules.ui = {Row:'outer'}";
    let check = "console.log(result.view('inner'))";
    assert_eq!(run_commonjs(&output, setup, check), "outerinner");

    let input = "/** @jsx h */\nimport { h, Card } from 'ui'; export const view = Card => <Card/>";
    let output = lower_preserved_jsx(input, "commonjs");
    let setup = "modules.ui = {h:t => t, Card:'imported'}";
    assert_eq!(run_commonjs(&output, setup, check), "inner");

    let input = "import Card from 'ui'; export const view = <Card/>;";
    let module = json!({"type":"commonjs","interop":"node"});
    let output = lower_preserved_jsx(input, module);
    let setup = "globalThis.React = {createElement:t => t}; modules.ui = function Card() {}";
    let check = "console.log(result.view === modules.ui)";
    assert_eq!(run_commonjs(&output, setup, check), "true");
}

#[test]
fn commonjs_reexports() {
    let setup = "modules.left = { x: 1, y: 2, default: 3 }; modules.right = { x: 4, z: 5 }; modules.side = {};";
    let input = "import 'side'; export * from 'left'; export * from 'right'; export { y as 'named export' } from 'left';";
    let output = commonjs(input);
    let logs = run_commonjs(
        &output,
        setup,
        "modules.left.y++;console.log(Object.keys(result).sort().join(','), result.y, result['named export'], calls.slice(-3).join(','))",
    );
    assert_eq!(logs, "named export,y,z 3 3 side,left,right");

    let input = "export * as source from 'left'; export { x } from 'right'; export * from 'left';";
    let output = commonjs(input);
    let logs = run_commonjs(
        &output,
        setup,
        "console.log(result.x, result.source.x, result.source.default === modules.left, calls.filter(x => x === 'left').length)",
    );
    assert_eq!(logs, "4 1 true 1");

    let input = "import value from 'dep'; export default value;";
    let setup = "modules.dep = {__esModule: true, default: 1, value: 2}";
    let output = commonjs(input);
    let logs = run_commonjs(
        &output,
        setup,
        "console.log(result.default, result.__esModule)",
    );
    assert_eq!(logs, "1 true");

    let options = json!({"module":{"type":"commonjs","interop":"node"}});
    let output = transform(input, options);
    let logs = run_commonjs(&output, setup, "console.log(result.default.value)");
    assert_eq!(logs, "2");

    let options = json!({"module":{"type":"commonjs","interop":"none"}});
    let output = transform(input, options);
    let logs = run_commonjs(
        &output,
        setup,
        "console.log(result.default, '__esModule' in result)",
    );
    assert_eq!(logs, "1 false");
}

#[test]
fn module_interop() {
    for format in ["commonjs", "amd", "umd"] {
        let babel = json!({"module":format});
        let node = json!({"module":{"type":format,"interop":"node"}});

        let input = "import read from 'dep'; export const value = read();";
        let setup = "let scans = 0; modules.dep = new Proxy(function () { return this === undefined }, {ownKeys(t) { scans++; return Reflect.ownKeys(t) }})";
        let check = "console.log(result.value, scans)";
        let output = transform(input, babel.clone());
        assert_eq!(run_module(format, &output, setup, check), "true 0");

        let output = transform(input, node.clone());
        assert!(!output.contains("@swc-next/helpers"));
        assert_eq!(run_module(format, &output, setup, check), "true 0");

        let input = "export { default as value } from 'dep';";
        let setup = "modules.dep = {__esModule:true, default:1}";
        let check = "modules.dep.default++; console.log(result.value)";
        let output = transform(input, babel.clone());
        assert_eq!(run_module(format, &output, setup, check), "2");

        let output = transform(input, node.clone());
        let check = "console.log(result.value === modules.dep)";
        assert_eq!(run_module(format, &output, setup, check), "true");

        let input = "export { default as value } from 'dep'; export * from 'dep';";
        let setup = "modules.dep = { n: 1 }";
        let check = "modules.dep.n++; console.log(result.value === modules.dep, result.n)";
        let output = transform(input, babel);
        assert_eq!(run_module(format, &output, setup, check), "true 2");

        let input = "export { n } from 'dep'; import value from 'dep'; export { value };";
        let output = transform(input, node);
        assert_eq!(run_module(format, &output, setup, check), "true 2");
    }

    let input =
        "import raw = require('dep'); import value from 'dep'; export const same = raw === value;";
    let setup = "modules.dep = {}";
    for format in ["amd", "umd"] {
        let options = json!({"filename":"entry.mts","transformer":{"module":format}});
        let output = compile(input, options);
        assert_eq!(run_amd(&output, setup, "console.log(result.same)"), "true");
    }

    let input = "import value from 'dep'; export function read() { return value; }";
    let output = systemjs(input);
    let setup = "modules.dep = { default:1 }";
    let check = "update('dep', { default:2 }); console.log(result.read())";
    assert_eq!(run_systemjs(&output, setup, check), "2");
}

#[test]
fn module_assumptions() {
    let setup = "modules.dep = {n:1, value:2, ['__proto__']:3}";
    let input = "export {n as x, n as '__proto__'} from 'dep'; export * from 'dep';";
    let assumptions = json!({"constantReexports":true,"enumerableModuleMeta":true});
    let check = "modules.dep.n++; modules.dep.value++; console.log(result.x, result.value, result.__proto__, Object.getPrototypeOf(result) === Object.prototype, Object.keys(result).includes('__esModule'))";
    for format in ["commonjs", "amd", "umd"] {
        let output = transform(input, json!({"module":format,"assumptions":assumptions}));
        let logs = if format == "amd" {
            run_amd(&output, setup, check)
        } else {
            run_commonjs(&output, setup, check)
        };
        assert_eq!(logs, "1 2 1 true true");
    }

    let input = "import {n} from 'dep'; export {n}; export let x = n; export function inc(){x++}";
    let options = json!({"module":"commonjs","assumptions":assumptions});
    let output = transform(input, options);
    assert!(output.contains("exports.n = void 0"));
    let logs = run_commonjs(
        &output,
        setup,
        "modules.dep.n++; result.inc(); console.log(result.n,result.x)",
    );
    assert_eq!(logs, "1 2");

    let options = json!({"module":"commonjs","assumptions":{"constantReexports":true,"noIncompleteNsImportDetection":true}});
    let output = transform(input, options);
    assert!(!output.contains("exports.n = void 0"));
    let logs = run_commonjs(
        &output,
        setup,
        "modules.dep.n++; console.log(result.n, Object.keys(result).includes('__esModule'))",
    );
    assert_eq!(logs, "1 false");
}

#[test]
fn module_syntax() {
    let input = "import(import.meta.resolve('./dep.js'))";
    for format in ["commonjs", "amd"] {
        let options = json!({"module":{"type":format,"importMeta":"preserve"}});
        let output = transform(input, options);
        assert!(output.contains("import.meta.resolve("));
        assert!(output.contains("_dynamic_import("));
        assert!(!output.contains("_module_meta("));

        let options = json!({"module":{"type":format,"dynamicImport":"preserve"}});
        let output = transform(input, options);
        assert!(output.contains("_module_meta("));
        assert!(!output.contains("import.meta"));
        assert!(!output.contains("_dynamic_import("));

        let options =
            json!({"module":{"type":format,"importMeta":"preserve","dynamicImport":"preserve"}});
        let output = transform(input, options);
        assert!(output.contains("import(import.meta.resolve("));
        assert!(!output.contains("@swc-next/helpers"));
    }
}

#[test]
fn commonjs_runtime() {
    let input = "export const f = (require) => import(require)";
    let output = commonjs(input);
    let logs = run_commonjs(
        &output,
        "modules.dep = 42",
        "result.f('dep').then(m => console.log(m.default))",
    );
    assert_eq!(logs, "42");

    let options = json!({"module":{"type":"commonjs","dynamicImport":"preserve"}});
    let output = transform(input, options);
    assert!(output.contains("import(require)"));

    let input =
        "export const url = import.meta.url; export const same = import.meta === import.meta";
    let output = commonjs(input);
    let logs = run_commonjs(
        &output,
        "modules.url = {pathToFileURL: path => ({href:'file://' + path})}",
        "console.log(result.url, result.same)",
    );
    assert_eq!(logs, "file:///src/file.js true");

    let input = "import type { T } from 'types'; import { Card } from 'ui'; export const view = <Card {...{x:2} as T} title='ok' />;";
    let options = json!({"module":"commonjs","target":"es2015"});
    let output = tsx(input, options);
    let setup = "modules.ui = {Card: 'example'}; modules['react/jsx-runtime'] = { jsx: (component, props) => component + props.x + props.title };";
    let logs = run_commonjs(
        &output,
        setup,
        "console.log(result.view, calls.length, new Set(calls).size)",
    );
    assert_eq!(logs, "example2ok 3 3");

    let input = "import obj = require('dep'); export = obj.value;";
    let options = json!({"filename":"entry.mts", "transformer":{"module":"commonjs"}});
    let output = compile(input, options);
    let logs = run_commonjs(&output, "modules.dep = {value: 9}", "console.log(result)");
    assert_eq!(logs, "9");

    let preserve =
        json!({"filename":"entry.ts","transformer":{"module":"preserve","target":"es2015"}});
    let input = "import obj = require('dep'); export = class { value = obj.value }";
    let output = compile(input, preserve);
    let logs = run_commonjs(
        &output,
        "modules.dep = {value: 7}",
        "console.log(new result().value)",
    );
    assert_eq!(logs, "7");

    let tsx = json!({"filename":"entry.tsx","transformer":{"jsx":{"runtime":"automatic"},"target":"es2015"}});
    let input = "export = <div />;";
    let output = compile(input, tsx);
    let setup = "modules['react/jsx-runtime'] = {jsx: type => type}";
    assert_eq!(run_commonjs(&output, setup, "console.log(result)"), "div");
}

fn run_amd(output: &str, setup: &str, check: &str) -> String {
    let code = serde_json::to_string(output).unwrap();
    let script = format!(
        r#"
        import * as helpers from "@swc-next/helpers";
        const modules = {{ "@swc-next/helpers": helpers, exports: {{}}, module: {{ uri: "src/main.js", id: "main" }} }};
        const load = ([name], resolve, reject) => name in modules ? resolve(modules[name]) : reject(name);
        load.toUrl = name => "/lib/" + name;
        modules.require = load;
        let id, result;
        function define(...args) {{
            if (args.length === 3) id = args.shift();
            const [deps, factory] = args;
            const value = factory(...deps.map(dep => modules[dep]));
            result = value === undefined ? modules.exports : value;
        }}
        define.amd = true;
        {setup}
        Function("define", "module", {code})(define, undefined);
        {check}"#
    );
    execute(&script).trim().to_owned()
}

#[test]
fn amd() {
    let input = "/// <amd-module name='counter' />\nimport { n } from 'dep'; export { n };";
    let output = transform(input, json!({"module":"amd"}));
    let logs = run_amd(
        &output,
        "modules.dep = {n: 1}",
        "modules.dep.n++; console.log(id, result.n)",
    );
    assert_eq!(logs, "counter 2");

    let input = "export const meta = import.meta;";
    let output = transform(input, json!({"module":"amd"}));
    let setup = "globalThis.document = {baseURI:'https://example.com/'}; globalThis.URL = class {constructor(uri, base) {this.href = base + uri}}";
    let check = "const m = result.meta; console.log(m.url, m.filename, m.dirname, m.main, m.resolve('dep'))";
    assert_eq!(
        run_amd(&output, setup, check),
        "https://example.com/src/main.js main.js /lib/. true /lib/dep"
    );

    let input = "const require = x => import(x); export { require }";
    let output = transform(input, json!({"module":"amd"}));
    let logs = run_amd(
        &output,
        "modules.dep = 42",
        "result.require('dep').then(m => console.log(m.default))",
    );
    assert_eq!(logs, "42");

    let input = "import dep = require('dep'); export = dep.value;";
    let options = json!({"filename":"entry.mts","transformer":{"module":"amd"}});
    let output = compile(input, options);
    let logs = run_amd(&output, "modules.dep = {value: 9}", "console.log(result)");
    assert_eq!(logs, "9");
}

#[test]
fn umd() {
    let options = json!({"filename":"dist/my-view.mjs","transformer":{"module":"umd"}});
    let input = "import { value } from '@scope/my-data'; export function read() { return value }";
    let output = compile(input, options);
    let setup = "modules['@scope/my-data'] = {value: 1}";
    let check = "modules['@scope/my-data'].value++; console.log(result.read())";
    assert_eq!(run_commonjs(&output, setup, check), "2");
    assert_eq!(run_amd(&output, setup, check), "2");

    let code = serde_json::to_string(&output).unwrap();
    let script = format!(
        "globalThis.myData = {{value: 1}}; Function('define','module',{code})(); myData.value++; console.log(myView.read())"
    );
    assert_eq!(execute(&script).trim(), "2");

    let options = json!({"filename":"entry.mts","transformer":{"module":"umd"}});
    let input = "import dep = require('dep'); export = dep.value;";
    let output = compile(input, options);
    let setup = "modules.dep = {value: 9}";
    assert_eq!(run_commonjs(&output, setup, "console.log(result)"), "9");
    assert_eq!(run_amd(&output, setup, "console.log(result)"), "9");
}

fn systemjs(input: &str) -> String {
    transform(input, json!({"module":"systemjs", "target":"es2015"}))
}

fn run_systemjs(output: &str, setup: &str, check: &str) -> String {
    let code = serde_json::to_string(output).unwrap();
    let script = format!(
        r#"
        import * as helpers from "@swc-next/helpers";
        const modules = {{ "@swc-next/helpers": helpers }};
        const result = Object.create(null);
        const publish = (key, value) => {{
            if (typeof key === 'string') return result[key] = value;
            return Object.assign(result, key);
        }};
        const context = {{ meta: {{url:"file:///main.js"}}, import: async name => modules[name] }};
        let registered, deps, attributes;
        function update(name, value) {{
            modules[name] = value;
            registered.setters[deps.indexOf(name)](value);
        }}
        const System = {{
            register(sources, factory, metadata) {{
                deps = sources;
                attributes = metadata;
                registered = factory(publish, context);
            }}
        }};
        Function('System', {code})(System);
        {setup}
        deps.forEach((name, i) => registered.setters[i](modules[name]));
        await registered.execute();
        {check}"#
    );
    execute(&script).trim().to_owned()
}

#[test]
fn systemjs_bindings() {
    let input =
        "export let x=0; export {x as other}; export function advance(){ return [x++, ++x, x+=2] }";
    let output = systemjs(input);
    let before = "console.log(typeof result.advance, result.x)";
    let after = "console.log(result.advance().join(','), result.x, result.other)";
    assert_eq!(
        run_systemjs(&output, before, after),
        "function undefined\n0,2,4 4 4"
    );

    let input = "export let {a, b = a+1} = {a:1}; export function set(obj) { ({a, b} = obj) }";
    let output = systemjs(input);
    let check =
        "try {result.set({a: 4, get b(){ throw 1 }})} catch {} console.log(result.a, result.b)";
    assert_eq!(run_systemjs(&output, "", check), "4 2");

    let input =
        "export function get(){return n} for (var n of [1,2]) { let n=42; n++ } export {n};";
    let output = systemjs(input);
    assert_eq!(
        run_systemjs(&output, "", "console.log(result.n, result.get())"),
        "2 2"
    );

    let input = "export class Counter { n=1; inc(){this.n++} }";
    let output = systemjs(input);
    let check = "const c = new result.Counter(); c.inc(); console.log(c.n)";
    assert_eq!(run_systemjs(&output, "", check), "2");
}

#[test]
fn systemjs_dependencies() {
    let input = "export { f }; import { f } from 'dep'; export const run = () => f();";
    let output = systemjs(input);
    let setup = "modules.dep = { f() { return this === undefined } }";
    let check =
        "console.log(result.run()); update('dep',{f:()=>2}); console.log(result.f(), result.run())";
    assert_eq!(run_systemjs(&output, setup, check), "true\n2 2");

    let input = "export * from 'a'; export * from 'b'; export {x as y} from 'b';";
    let output = systemjs(input);
    let setup = "modules.a = {x:1, y:2, z:3}; modules.b = {x:4, default:5};";
    let check = "update('a',{x:10, y:20, z:30}); console.log(Object.keys(result).sort().join(','), result.y, result.z)";
    assert_eq!(run_systemjs(&output, setup, check), "y,z 4 30");

    let input = "import data from 'data.json' with {type:'json'}; export default data;";
    let output = systemjs(input);
    let setup = "modules['data.json'] = {default:123}";
    let check = "console.log(result.default, attributes[0].assert.type)";
    assert_eq!(run_systemjs(&output, setup, check), "123 json");
}

#[test]
fn systemjs_async() {
    let input =
        "export const value = (await import('data')).x; export const url = import.meta.url;";
    let output = systemjs(input);
    assert!(!output.contains("await "));
    let setup = "modules.data = {x: 42}";
    let check = "console.log(result.value, result.url)";
    assert_eq!(run_systemjs(&output, setup, check), "42 file:///main.js");

    let input = "export let sum=0; for await (const x of [1,2]) sum+=x";
    let output = systemjs(input);
    let check = "console.log(result.sum)";
    assert_eq!(run_systemjs(&output, "", check), "3");

    let options = json!({"module":"systemjs", "target":"es2022"});
    let output = transform(input, options);
    assert!(output.contains("async function"));
    assert_eq!(run_systemjs(&output, "", check), "3");
}

#[test]
fn define() {
    let options = json!({"define":{"env":"{}","env.MODE":"'prod'","typeof env.MODE":"'string'","import.meta.env.X":"42"}});
    let input = "console.log(typeof env.MODE, env['MODE'], import.meta.env.X, (env => env.MODE)({MODE: 'local'}))";
    let output = transform(input, options);
    assert_eq!(execute(&output).trim(), "string prod 42 local");

    let options = json!({"define":{"obj.prop":"10","obj.prop.x":"9","KEY":"'x'"}});
    let input = "globalThis.obj = {prop:{x:1}}; obj.prop[KEY]++; delete obj.prop.x; console.log(obj.prop.x, KEY in globalThis.obj.prop)";
    let output = transform(input, options);
    assert_eq!(execute(&output).trim(), "9 false");

    let options = json!({"define":{"A":"B","B":"42","C":"C.value","OK":"true"}});
    let input = "globalThis.B = 1; globalThis.C = {value:2}; console.log(A, B, C, {OK}.OK, A)";
    let output = transform(input, options);
    assert_eq!(execute(&output).trim(), "1 42 2 true 1");

    let options = json!({"define":{"LOOKUP":"x=>x?.n ?? read()", "read":"false"}, "module":"commonjs","target":"es2020"});
    let input =
        "import {read} from 'pkg'; declare const LOOKUP: Function; export const f = LOOKUP;";
    let output = tsx(input, options);
    let setup = "modules.pkg = {read(){return this === undefined ? 5 : -1}}";
    assert_eq!(
        run_commonjs(&output, setup, "console.log(result.f({n:1}), result.f())"),
        "1 5"
    );

    let options =
        json!({"define":{"C":"class { #x=3; get(){return this.#x} }"}, "target":"es2022"});
    let input = "console.log(new C().get(), new C().get())";
    let output = transform(input, options);
    assert_eq!(execute(&output).trim(), "3 3");

    let options = json!({"transformer":{"define":{"a + b":"1","A":"let x = 0"}}});
    let result = transform_js_v2("const x = 1;", serde_json::from_value(options).unwrap()).unwrap();
    assert_eq!(result.diagnostics.len(), 2);
    assert!(result.code.is_empty());
}

#[test]
fn polyfill_usage() {
    let polyfill = json!({"mode":"usage-global","coreJs":"3.38","target":{"ie":"11"}});
    let options = json!({"polyfill":polyfill});
    let source = "export const run = (Promise, Array) => Promise.resolve(Array.from(items))";
    let output = transform(source, options.clone());
    assert!(!output.contains("core-js"));

    let source = "export const run = async () => window.Promise.allSettled(jobs)";
    let output = transform(source, options.clone());
    assert_eq!(output.matches("/es.promise.js").count(), 1);
    assert!(output.contains("/es.promise.all-settled.js"));

    let source =
        "import 'core-js/modules/es.promise.js'; export const load = () => import('./chunk')";
    let output = transform(source, options.clone());
    assert_eq!(output.matches("/es.promise.js").count(), 1);

    let source = "export const check = value => 'includes' in value";
    let output = transform(source, options.clone());
    assert!(output.contains("/es.array.includes.js"));
    assert!(output.contains("/es.string.includes.js"));

    let source = "export const copy = xs => [...xs]";
    let output = transform(source, options.clone());
    assert!(output.contains("/es.array.iterator.js"));

    let source = "export const copy = obj => ({...obj})";
    let output = transform(source, options);
    assert!(!output.contains("/es.array.iterator.js"));

    let substitutions = json!({"polyfill":polyfill,"define":{"Source":"Array","Promise":"P"}});
    let output = transform("export const {from} = Source;", substitutions.clone());
    assert!(output.contains("/es.array.from.js"));

    let output = transform("export const p = Promise.resolve(1);", substitutions);
    assert!(!output.contains("/es.promise.js"));

    let older = json!({"mode":"usage-global","coreJs":"3.27","target":{"ie":"11"}});
    let source = "export const result = Array.fromAsync(values)";
    let output = transform(source, json!({"polyfill":older}));
    assert!(!output.contains("array.from-async"));

    let mut proposals = older;
    proposals["proposals"] = json!(true);
    let output = transform(source, json!({"polyfill":proposals}));
    assert!(output.contains("/esnext.array.from-async.js"));
}

#[test]
fn polyfill_entry() {
    let polyfill = json!({"mode":"entry-global","coreJs":"3.38","target":{"ie":"11"}});
    let commonjs = json!({"module":"commonjs","polyfill":polyfill});
    let source = "import 'before'; import 'core-js/modules/es.promise'; import 'core-js/modules/es.promise.js'; import 'after';";
    let output = transform(source, commonjs);
    let setup = "modules.before = modules.after = modules['core-js/modules/es.promise.js'] = {}";
    let logs = run_commonjs(&output, setup, "console.log(calls.join(','))");
    assert_eq!(logs, "before,core-js/modules/es.promise.js,after");

    let script = json!({"filename":"input.cjs","transformer":{"polyfill":polyfill}});
    let output = compile("require('core-js/es/promise');", script.clone());
    assert!(output.contains("require(\"core-js/modules/es.promise.js\")"));

    let output = compile(
        "function require() {} require('core-js/es/promise');",
        script,
    );
    assert!(!output.contains("core-js/modules/"));

    let source = "import value from 'core-js/es/promise'; export default value";
    let output = transform(source, json!({"polyfill":polyfill}));
    assert!(!output.contains("core-js/modules/"));
}
