use swc_next_type_strip::{Severity, UnsupportedSyntax, UnsupportedSyntaxKind};

use super::*;

const CHAIN_LENGTH: usize = 50_000;

fn strip_with_small_stack(source: String) -> (String, Option<UnsupportedSyntax>) {
    std::thread::Builder::new()
        .stack_size(1024 * 1024)
        .spawn(move || {
            let allocator = Allocator::default();
            let parsed = parse(&allocator, &source, Lang::Ts);
            assert!(parsed.diagnostics.is_empty());
            let result = strip_types(&parsed.ast);
            (result.code.into_owned(), result.unsupported_syntax)
        })
        .unwrap()
        .join()
        .unwrap()
}

#[track_caller]
fn assert_strip_after_parse_error(input: &str, expected: &str, source_fragment: &str) {
    let allocator = Allocator::default();
    let parsed = parse(&allocator, input, Lang::Ts);
    assert_eq!(parsed.diagnostics.len(), 1);
    let diagnostic = &parsed.diagnostics[0];
    assert_eq!(diagnostic.severity, Severity::Error);
    let span = diagnostic.span;
    assert_eq!(
        input.get(span.start as usize..span.end as usize),
        Some(source_fragment),
    );

    let result = assert_stripped_output(&parsed.ast, expected);
    assert!(result.unsupported_syntax.is_none());
}

#[test]
fn assertions() {
    assert_strip!("const x = value as string;", "const x = value          ;");

    assert_strip!(
        "const value = [1, 2] as const;",
        "const value = [1, 2]         ;",
    );

    assert_strip!(
        "const x = value satisfies Type;",
        "const x = value               ;",
    );

    assert_strip!("const x = value!;", "const x = value ;");

    assert_strip!("const value = expr!!!;", "const value = expr   ;");

    assert_strip!(
        "const value = (expr as A)! satisfies B;",
        "const value = (expr     )             ;",
    );

    assert_strip_with_error!(
        "const x = <number>value;",
        "const x =         value;",
        at: "<number>",
    );

    assert_strip!(
        "const value = input as unknown satisfies Type;",
        "const value = input                          ;",
    );

    assert_strip!(
        "let value = ['csv', 'json'] as (`csv` | `json`)[];",
        "let value = ['csv', 'json']                      ;",
    );

    assert_strip!(
        "const value = 1 * 1 as number + 2;",
        "const value = 1 * 1           + 2;",
    );

    assert_strip!(
        "const value = 2 * 3 as number * 2;",
        "const value = 2 * 3           * 2;",
    );

    assert_strip_after_parse_error(
        "const value = -input as number ** 2;",
        "const value = -input           ** 2;",
        "-input",
    );

    assert_strip_after_parse_error(
        "await input as any satisfies number ** 2;",
        "await input                         ** 2;",
        "await input",
    );

    assert_strip!(
        "const value = (-input) as number ** 2;",
        "const value = (-input)           ** 2;",
    );

    assert_strip!(
        "const value = (await input) as number ** 2;",
        "const value = (await input)           ** 2;",
    );

    assert_strip!("value as T\n/re/g.test(s);", "value     \n/re/g.test(s);");

    assert_strip!("value!\n/'re'/g;", "value \n/'re'/g;");

    assert_strip!("`${value as T}}`;", "`${value     }}`;");
}

#[test]
fn type_arguments() {
    assert_strip_after_parse_error("hello<T>.world<U>;", "hello   .world   ;", ".");

    assert_strip!("(hello<T>).world<U>;", "(hello   ).world   ;");

    assert_strip!(
        "const value = (fn<A>)! as B;",
        "const value = (fn   )      ;",
    );

    assert_strip!(
        "const value = (make!)<Type>;",
        "const value = (make )      ;",
    );

    assert_strip!(
        "const value = (fn!)<T>(argument!);",
        "const value = (fn )   (argument );",
    );

    assert_strip!("fn!?.<Type>(value);", "fn ?.      (value);");

    assert_strip!(
        "const value = new (Map!)<Key, Value>();",
        "const value = new (Map )            ();",
    );

    assert_strip!("@decorate<Type>\nclass C {}", "@decorate      \nclass C {}");
}

#[test]
fn assignment_targets() {
    assert_strip!("[left!, right!] = values;", "[left , right ] = values;");

    assert_strip!("[left as Type] = values;", "[left        ] = values;");

    assert_strip!(
        "[left satisfies Type] = values;",
        "[left               ] = values;",
    );
}

#[test]
fn jsx() {
    assert_strip!(
        lang: tsx,
        "const element = <div>{value as string}</div>;",
        "const element = <div>{value          }</div>;",
    );

    assert_strip!(
        lang: tsx,
        "const element = <Component<Type> />;",
        "const element = <Component       />;",
    );

    assert_strip!(
        lang: tsx,
        "const element = <Component render={(value: Type) => value} />;",
        "const element = <Component render={(value      ) => value} />;",
    );
}

#[test]
fn literals() {
    assert_strip!(
        r"const value = [/as\s+Type/, input as Type];",
        r"const value = [/as\s+Type/, input        ];",
    );

    assert_strip!(
        "const value = `as Type ${input as Type}`;",
        "const value = `as Type ${input        }`;",
    );
}

#[test]
fn expression_chains() {
    let initializer = vec!["a"; CHAIN_LENGTH].join("+");
    let source = format!("declare namespace N {{ const value = {initializer} + <number>1; }}");
    let expected = format!(";{}", " ".repeat(source.len() - 1));
    let (code, unsupported) = strip_with_small_stack(source);
    assert_eq!(code, expected);
    assert_eq!(
        unsupported.unwrap().kind,
        UnsupportedSyntaxKind::TypeAssertion
    );

    let source = format!("x = {};", vec!["a"; CHAIN_LENGTH].join("+"));
    let (code, unsupported) = strip_with_small_stack(source.clone());
    assert_eq!(code, source);
    assert!(unsupported.is_none());

    let source = format!("x = {};", vec!["a"; CHAIN_LENGTH].join("||"));
    let (code, unsupported) = strip_with_small_stack(source.clone());
    assert_eq!(code, source);
    assert!(unsupported.is_none());

    let source = format!("x = a{};", ".b".repeat(CHAIN_LENGTH));
    let (code, unsupported) = strip_with_small_stack(source.clone());
    assert_eq!(code, source);
    assert!(unsupported.is_none());

    let source = format!("x = a{};", "[b]".repeat(CHAIN_LENGTH));
    let (code, unsupported) = strip_with_small_stack(source.clone());
    assert_eq!(code, source);
    assert!(unsupported.is_none());

    let source = format!("x = a{};", "()".repeat(CHAIN_LENGTH));
    let (code, unsupported) = strip_with_small_stack(source.clone());
    assert_eq!(code, source);
    assert!(unsupported.is_none());

    let source = format!("x = a{};", "?.b".repeat(CHAIN_LENGTH));
    let (code, unsupported) = strip_with_small_stack(source.clone());
    assert_eq!(code, source);
    assert!(unsupported.is_none());

    let source = format!("x = a{};", "`x`".repeat(CHAIN_LENGTH));
    let (code, unsupported) = strip_with_small_stack(source.clone());
    assert_eq!(code, source);
    assert!(unsupported.is_none());
}

#[test]
fn type_expression_chains() {
    let source = format!("x = a{};", "!".repeat(CHAIN_LENGTH));
    let (code, unsupported) = strip_with_small_stack(source);
    assert_eq!(code, format!("x = a{};", " ".repeat(CHAIN_LENGTH)));
    assert!(unsupported.is_none());

    let source = format!("x = a{};", " as any".repeat(CHAIN_LENGTH));
    let (code, unsupported) = strip_with_small_stack(source);
    assert_eq!(code, format!("x = a{};", "       ".repeat(CHAIN_LENGTH)));
    assert!(unsupported.is_none());

    let source = format!("x = a{};", " satisfies any".repeat(CHAIN_LENGTH));
    let (code, unsupported) = strip_with_small_stack(source);
    assert_eq!(
        code,
        format!("x = a{};", "              ".repeat(CHAIN_LENGTH))
    );
    assert!(unsupported.is_none());

    let source = format!("x = a{};", "<T>?.()".repeat(CHAIN_LENGTH));
    let (code, unsupported) = strip_with_small_stack(source);
    assert_eq!(code, format!("x = a{};", "   ?.()".repeat(CHAIN_LENGTH)));
    assert!(unsupported.is_none());

    let source = format!("x = a{};", "<T>(b!)[c as C]?.d!".repeat(CHAIN_LENGTH));
    let (code, unsupported) = strip_with_small_stack(source);
    assert_eq!(
        code,
        format!("x = a{};", "   (b )[c     ]?.d ".repeat(CHAIN_LENGTH))
    );
    assert!(unsupported.is_none());
}

#[test]
fn chain_children() {
    assert_strip!(
        "x = f<A>(b! + c!, d as D)<B>(e!)[f as F]!.g satisfies G;\n",
        "x = f   (b  + c , d     )   (e )[f     ] .g            ;\n",
    );

    assert_strip!(
        "x = tag<T>`a${b as B}`<U>`c${d!}`;\n",
        "x = tag   `a${b     }`   `c${d }`;\n",
    );

    assert_strip!(
        "f<T>(a! as A)?.[b as B]?.(c satisfies C);\n",
        "f   (a      )?.[b     ]?.(c            );\n",
    );

    assert_strip!("a as A as B\n(c)\n", "a     ;    \n(c)\n");
}
