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
fn regexp() {
    let input = r#"const RegExp = null; console.log(/a.b/s.test("a\nb"))"#;
    let output = equivalent(input, "es2015");
    assert!(output.contains("new globalThis.RegExp("));

    let input = r#"console.log(/(?<=x)\d+/.exec("x42")[0])"#;
    let output = equivalent(input, "es2017");
    assert!(output.contains("new RegExp("));

    let output = transform(input, json!({"target":{"safari":"16.4"}}));
    assert!(!output.contains("new RegExp("));

    let input = r#"console.log(/\p{Letter}/u.test("λ"))"#;
    let output = equivalent(input, "es2015");
    assert!(output.contains("new RegExp("));

    let input = r#"console.log(/(?<letter>x)/d.exec("x").indices.groups.letter)"#;
    let output = equivalent(input, "es2021");
    assert!(output.contains("new RegExp("));

    let input = r#"console.log(/[(?<=)]/.test("("), /\(\?<x>/.test("(?<x>"))"#;
    let output = equivalent(input, "es2015");
    assert!(!output.contains("new RegExp("));

    let input = r#"console.log(/(?<x>a)|(?<x>b)/.exec("b").groups.x)"#;
    let output = transform(input, json!({"target":"es2024"}));
    assert!(output.contains("new RegExp("));

    let input = r#"console.log(/(?<x>a)|(?<\u0078>b)/.exec("b").groups.x)"#;
    let output = transform(input, json!({"target":"es2024"}));
    assert!(output.contains("new RegExp("));

    let output = transform(input, json!({"target":"es2025"}));
    assert!(!output.contains("new RegExp("));

    let input = r#"const re = /(?<x>a)|(?<\u{79}>b)/u"#;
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
    let result = transform_js_v2(input, serde_json::from_value(options.clone()).unwrap());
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

    let input = "try { class A { [A.name] = 1 } } catch (e) { console.log(e.name) }";
    lower_fields(input);

    let input =
        "const C = class { static name() { return 42 } static n = this.name() }; console.log(C.n)";
    lower_fields(input);
}

#[test]
fn class_parameter_properties() {
    let source = "class C { value = this.x; constructor(public x: number) {} } const c = new C(42); console.log(c.x, c.value)";
    let native = json!({"filename":"input.mts","transformer":{"target":"es2022"}});
    let output = compile(source, native);
    assert_eq!(execute(&output).trim(), "42 undefined");

    let lowered = json!({"filename":"input.mts","transformer":{"target":"es2015"}});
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
