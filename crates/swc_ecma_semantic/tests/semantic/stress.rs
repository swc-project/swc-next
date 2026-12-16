use std::fmt::Write;

use super::support::{analysis::with_semantic, options::TestOptions};
use swc_next_ecma_ast::{Ast, Lang, ScopeId, SourceType, SymbolId};
use swc_next_ecma_semantic::{ReferenceSpace, Semantic, SyntaxChecks};

fn check(source: &str, inspect: impl Fn(&Ast<'_>, &Semantic<'_>)) {
    let module = TestOptions::new(Lang::Ts, SourceType::Module);
    for options in [module, module.syntax(SyntaxChecks::empty())] {
        with_semantic(source, options, |ast, semantic| inspect(ast, &semantic));
    }
}

fn symbol(ast: &Ast<'_>, semantic: &Semantic<'_>, name: &str) -> SymbolId {
    let mut matches = semantic
        .symbol_names()
        .iter_enumerated()
        .filter_map(|(id, &symbol_name)| {
            (ast.get_wtf8(symbol_name).as_bytes() == name.as_bytes()).then_some(id)
        });
    let id = matches.next().unwrap();
    assert!(matches.next().is_none());
    id
}

fn assert_alias_chain(source: &str, name: &str) {
    check(source, |ast, semantic| {
        let alias = semantic.binding(ScopeId::MODULE, name.as_bytes()).unwrap();
        let _terminal = symbol(ast, semantic, "A20000");
        let [id] = *semantic.uses(alias) else {
            panic!("expected one alias use")
        };
        let reference = semantic.reference(id);
        assert_eq!(reference.symbol, Some(alias));
        assert_eq!(reference.flags.space, ReferenceSpace::Namespace);
        assert!(!reference.flags.is_read());
        assert!(!reference.flags.is_write());
        assert_eq!(
            semantic.lookup(reference.scope, name.as_bytes(), reference.flags.space),
            Some(alias)
        );
    });
}

#[test]
fn long_import_alias_chains() {
    let mut source = String::new();
    for i in 0..20_000 {
        writeln!(source, "import A{i} = A{};", i + 1).unwrap();
    }
    source.push_str("namespace A20000 { export interface T {} }\ntype Result = A0.T;");
    assert_alias_chain(&source, "A0");

    let mut source = String::from("namespace N {\n");
    for i in 0..20_000 {
        writeln!(source, "export import A{i} = N.A{};", i + 1).unwrap();
    }
    source.push_str("export namespace A20000 { export interface T {} } }\nimport Root = N.A0;\ntype Result = Root.T;");
    assert_alias_chain(&source, "Root");
}
