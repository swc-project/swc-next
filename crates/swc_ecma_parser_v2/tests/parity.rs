use std::{fs, path::PathBuf};

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Lang, SourceType};
use swc_next_ecma_codegen::{Options as CodegenOptions, generate};

fn parse_and_emit(
    source: &str,
    lang: Lang,
    source_type: SourceType,
) -> (String, String, usize, usize) {
    let alloc1 = Allocator::default();
    let opts1 = swc_next_ecma_parser::Options {
        source_type,
        lang,
        ..Default::default()
    };
    let r1 = swc_next_ecma_parser::Parser::init(
        &alloc1,
        source,
        opts1,
        swc_next_ecma_parser::NoTokenParserConfig,
    )
    .parse();
    let code1 = generate(&r1.ast, CodegenOptions::default()).code;

    let alloc2 = Allocator::default();
    let opts2 = swc_next_ecma_parser_v2::Options {
        source_type,
        lang,
        ..Default::default()
    };
    let r2 = swc_next_ecma_parser_v2::Parser::init(
        &alloc2,
        source,
        opts2,
        swc_next_ecma_parser_v2::NoTokenParserConfig,
    )
    .parse();
    let code2 = generate(&r2.ast, CodegenOptions::default()).code;

    (code1, code2, r1.diagnostics.len(), r2.diagnostics.len())
}

fn assert_parity(source: &str, lang: Lang, source_type: SourceType) {
    let (code1, code2, e1, e2) = parse_and_emit(source, lang, source_type);
    assert_eq!(e1, 0, "v1 diagnostics on {source:?}");
    assert_eq!(e2, 0, "v2 diagnostics on {source:?}");
    if code1 != code2 {
        let diff_pos = code1
            .bytes()
            .zip(code2.bytes())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| code1.len().min(code2.len()));
        let start = diff_pos.saturating_sub(80);
        let end1 = (diff_pos + 120).min(code1.len());
        let end2 = (diff_pos + 120).min(code2.len());
        panic!(
            "AST/codegen mismatch at byte {diff_pos}:\n--- v1 ---\n{}\n--- v2 ---\n{}",
            &code1[start..end1],
            &code2[start..end2]
        );
    }
}

fn assert_js_parity(source: &str, source_type: SourceType) {
    assert_parity(source, Lang::Js, source_type);
}

#[test]
fn js_benchmark_files_codegen_parity() {
    let bench_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tasks/benchmark/files");
    let mut files: Vec<PathBuf> = fs::read_dir(&bench_dir)
        .expect("read benchmark files dir")
        .filter_map(|e| {
            let p = e.ok()?.path();
            (p.extension().and_then(|s| s.to_str()) == Some("js")).then_some(p)
        })
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no .js benchmark files found");

    for path in files {
        let src = fs::read_to_string(&path).unwrap();
        let name = path.file_name().unwrap().to_string_lossy();
        let (code1, code2, e1, e2) = parse_and_emit(&src, Lang::Js, SourceType::Script);
        assert_eq!(e1, 0, "v1 errors on {name}");
        assert_eq!(e2, 0, "v2 errors on {name}");
        if code1 != code2 {
            let diff_pos = code1
                .bytes()
                .zip(code2.bytes())
                .position(|(a, b)| a != b)
                .unwrap_or_else(|| code1.len().min(code2.len()));
            let start = diff_pos.saturating_sub(100);
            let end1 = (diff_pos + 160).min(code1.len());
            let end2 = (diff_pos + 160).min(code2.len());
            panic!(
                "Codegen mismatch in {name} at byte {diff_pos} (len v1={}, v2={}):\n--- v1 ---\n{}\n--- v2 ---\n{}",
                code1.len(),
                code2.len(),
                &code1[start..end1],
                &code2[start..end2]
            );
        }
    }
}

#[test]
fn js_core_constructs_parity() {
    assert_js_parity("\"use strict\";\nlet x = 1 + 2 * 3;", SourceType::Script);
    assert_js_parity(
        "const f = x => x + 1; const g = (a, b = 2, ...c) => ({ a, b, c });",
        SourceType::Module,
    );
    assert_js_parity(
        "const h = async x => await x; const k = async (a, b) => { return a + b; };",
        SourceType::Module,
    );
    assert_js_parity(
        "let [a, , b = 1, ...rest] = arr; ({ x, y: z = 2, ...o } = obj);",
        SourceType::Script,
    );
    assert_js_parity(
        "for (let i = 0; i < 10; i++) { if (i === 5) continue; break; }",
        SourceType::Script,
    );
    assert_js_parity(
        "for (const k in obj) {} for (const v of list) {} async function f() { for await (const x of s) {} }",
        SourceType::Module,
    );
    assert_js_parity(
        "class A extends B { static x = 1; #p = 2; get v() { return this.#p; } async *gen(a) { yield* a; } }",
        SourceType::Module,
    );
    assert_js_parity(
        "const s = `head ${a + b} mid ${c} tail`; const t = tag`raw\\n${1}`;",
        SourceType::Module,
    );
    assert_js_parity(
        "const r = /foo\\/bar[a-z]/gim; const d = a / b / c;",
        SourceType::Script,
    );
    assert_js_parity(
        "const n = [0, 42, 0xff, 0o77, 0b1010, 1.5e-3, 1_000_000, 123n];",
        SourceType::Script,
    );
    assert_js_parity(
        "import def, { a as b, c } from 'mod'; export { b as default }; export * as ns from 'mod';",
        SourceType::Module,
    );
    assert_js_parity(
        "label: while (true) { try { throw new Error('x'); } catch ({ message }) { break label; } finally {} }",
        SourceType::Script,
    );
    assert_js_parity("const x = a?.b?.(1, 2)?.[3] ?? c?.d;", SourceType::Module);
    assert_js_parity(
        "<!-- html comment\nvar a = 1;\n--> closing",
        SourceType::Script,
    );
    assert_js_parity("function f() { return\n 1; }", SourceType::Script);
    assert_js_parity(
        "const \\u0061 = 1; const obj = { get foo() { return 1; }, set foo(v) {}, async m() {}, *g() {} };",
        SourceType::Module,
    );
}

#[test]
fn jsx_benchmark_file_codegen_parity() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tasks/benchmark/files/RadixUIAdoptionSection.jsx");
    let src = fs::read_to_string(&path).unwrap();
    let (code1, code2, e1, e2) = parse_and_emit(&src, Lang::Jsx, SourceType::Module);
    assert_eq!(e1, 0, "v1 errors on RadixUIAdoptionSection.jsx");
    assert_eq!(e2, 0, "v2 errors on RadixUIAdoptionSection.jsx");
    if code1 != code2 {
        let diff_pos = code1
            .bytes()
            .zip(code2.bytes())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| code1.len().min(code2.len()));
        let start = diff_pos.saturating_sub(100);
        let end1 = (diff_pos + 160).min(code1.len());
        let end2 = (diff_pos + 160).min(code2.len());
        panic!(
            "Codegen mismatch in RadixUIAdoptionSection.jsx at byte {diff_pos}:\n--- v1 ---\n{}\n--- v2 ---\n{}",
            &code1[start..end1],
            &code2[start..end2]
        );
    }
}

#[test]
fn ts_and_tsx_benchmark_files_codegen_parity() {
    let bench_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tasks/benchmark/files");
    let mut files: Vec<PathBuf> = fs::read_dir(&bench_dir)
        .expect("read benchmark files dir")
        .filter_map(|e| {
            let p = e.ok()?.path();
            matches!(p.extension().and_then(|s| s.to_str()), Some("ts" | "tsx")).then_some(p)
        })
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no .ts/.tsx benchmark files found");

    for path in files {
        let src = fs::read_to_string(&path).unwrap();
        let name = path.file_name().unwrap().to_string_lossy();
        let lang = Lang::from_path(&path.to_string_lossy());
        let (code1, code2, e1, e2) = parse_and_emit(&src, lang, SourceType::Module);
        assert_eq!(e1, 0, "v1 errors on {name}");
        assert_eq!(e2, 0, "v2 errors on {name}");
        if code1 != code2 {
            let diff_pos = code1
                .bytes()
                .zip(code2.bytes())
                .position(|(a, b)| a != b)
                .unwrap_or_else(|| code1.len().min(code2.len()));
            let start = diff_pos.saturating_sub(100);
            let end1 = (diff_pos + 160).min(code1.len());
            let end2 = (diff_pos + 160).min(code2.len());
            panic!(
                "Codegen mismatch in {name} at byte {diff_pos} (len v1={}, v2={}):\n--- v1 ---\n{}\n--- v2 ---\n{}",
                code1.len(),
                code2.len(),
                &code1[start..end1],
                &code2[start..end2]
            );
        }
    }
}

#[test]
fn ts_and_tsx_core_constructs_parity() {
    assert_parity(
        "interface Foo<T extends Bar = Baz> extends Qux<T> { readonly a?: number; [k: string]: unknown; (x: T): void; }",
        Lang::Ts,
        SourceType::Module,
    );
    assert_parity(
        "type Mapped<T> = { -readonly [K in keyof T as `get_${string & K}`]-?: T[K] extends infer U ? U : never };",
        Lang::Ts,
        SourceType::Module,
    );
    assert_parity(
        "enum Color { Red = 1, Green, Blue = 'b' }\nconst enum Flags { A = 1 << 0, B = 1 << 1 }",
        Lang::Ts,
        SourceType::Module,
    );
    assert_parity(
        "declare namespace A.B { export interface C { x: number } }\ndeclare global { var g: string; }",
        Lang::Ts,
        SourceType::Module,
    );
    assert_parity(
        "import fs = require('fs');\nexport = fs;",
        Lang::Ts,
        SourceType::Module,
    );
    assert_parity(
        "export as namespace MyLib;\nimport type { Foo } from './foo';\nexport type { Foo };",
        Lang::Ts,
        SourceType::Module,
    );
    assert_parity(
        "abstract class Base<T> { constructor(public readonly id: T, private name?: string) {} abstract run(): void; }",
        Lang::Ts,
        SourceType::Module,
    );
    assert_parity(
        "function f(x: number): number;\nfunction f(x: string): string;\nfunction f(x: number | string) { return x; }",
        Lang::Ts,
        SourceType::Module,
    );
    assert_parity(
        "function isStr(x: unknown): x is string { return typeof x === 'string'; }\nfunction assertOk(x: unknown): asserts x is number {}",
        Lang::Ts,
        SourceType::Module,
    );
    assert_parity(
        "const a = <number>x;\nconst b = x as const;\nconst c = obj satisfies Record<string, number>;",
        Lang::Ts,
        SourceType::Module,
    );
    assert_parity(
        "const fn1 = <T,>(x: T): T => x;\nconst fn2 = async <const T extends string>(x: T) => x;",
        Lang::Tsx,
        SourceType::Module,
    );
    assert_parity(
        "const Comp = ({ a, b = 1, ...rest }: Props) => <Box<string> className=\"p-2\" data-x={a}>{b}<span /></Box>;",
        Lang::Tsx,
        SourceType::Module,
    );
}
