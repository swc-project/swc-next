use std::collections::BTreeMap;

use super::options::TestOptions;
use serde::Serialize;
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::Ast;
use swc_next_ecma_parser::{NoTokenParserConfig, Parser};
use swc_next_ecma_semantic::{
    AnalyzeOptions, Declaration, Reference, Semantic, check_syntax, scope::Scope,
};

#[derive(Debug, Default, Eq, PartialEq, Serialize)]
pub(crate) struct DiagnosticCounts {
    pub(crate) parser: usize,
    pub(crate) semantic: usize,
}

#[track_caller]
pub(crate) fn with_semantic<T>(
    source: &str,
    options: TestOptions,
    inspect: impl Fn(&Ast<'_>, Semantic<'_>) -> T,
) -> T {
    let (result, diagnostics) = analyze_fixture(source, options, inspect);
    assert_eq!(diagnostics, DiagnosticCounts::default());
    result
}

#[track_caller]
pub(crate) fn analyze_fixture<T>(
    source: &str,
    options: TestOptions,
    inspect: impl Fn(&Ast<'_>, Semantic<'_>) -> T,
) -> (T, DiagnosticCounts) {
    let allocator = Allocator::new();
    let parsed = Parser::init(&allocator, source, options.parser, NoTokenParserConfig).parse();
    // SAFETY: Every handle inspected below belongs to this AST and its allocator.
    let ast = unsafe { parsed.ast.ast() };
    let result = swc_next_ecma_semantic::analyze(
        &parsed.ast,
        AnalyzeOptions {
            check_syntax: options.checks,
        },
    );
    assert_eq!(
        result.diagnostics,
        check_syntax(&parsed.ast, options.checks)
    );
    let diagnostics = DiagnosticCounts {
        parser: parsed.diagnostics.len(),
        semantic: result.diagnostics.len(),
    };
    let semantic = result.semantic.into_parts().1;
    assert_indexes(ast, &semantic);
    if !options.checks.is_empty() {
        let unchecked = swc_next_ecma_semantic::analyze(&parsed.ast, AnalyzeOptions::default());
        assert!(unchecked.diagnostics.is_empty());
        let unchecked = unchecked.semantic.into_parts().1;
        assert_indexes(ast, &unchecked);
        assert_semantic_parity(&semantic, &unchecked);
    }
    (inspect(ast, semantic), diagnostics)
}

fn assert_semantic_parity(checked: &Semantic<'_>, unchecked: &Semantic<'_>) {
    let scope_fields = |s: Scope| {
        (
            s.active,
            s.node,
            s.kind,
            s.parent,
            s.hoist_target,
            s.function_body,
            s.flags.strict,
            s.flags.arguments_barrier,
        )
    };
    let checked_scopes: Vec<_> = checked
        .iter_scopes()
        .map(|e| (e.id, scope_fields(e.scope)))
        .collect();
    let unchecked_scopes: Vec<_> = unchecked
        .iter_scopes()
        .map(|e| (e.id, scope_fields(e.scope)))
        .collect();
    assert_eq!(checked_scopes, unchecked_scopes);

    let checked_symbols: Vec<_> = checked
        .iter_symbols()
        .map(|e| (e.id, e.symbol.name, e.symbol.flags, e.symbol.declaration))
        .collect();
    let unchecked_symbols: Vec<_> = unchecked
        .iter_symbols()
        .map(|e| (e.id, e.symbol.name, e.symbol.flags, e.symbol.declaration))
        .collect();
    assert_eq!(checked_symbols, unchecked_symbols);

    let checked_decls: Vec<_> = checked
        .iter_declarations()
        .map(|e| {
            (
                e.id,
                e.declaration.node,
                e.declaration.symbol,
                e.declaration.scope,
                e.declaration.flags,
            )
        })
        .collect();
    let unchecked_decls: Vec<_> = unchecked
        .iter_declarations()
        .map(|e| {
            (
                e.id,
                e.declaration.node,
                e.declaration.symbol,
                e.declaration.scope,
                e.declaration.flags,
            )
        })
        .collect();
    assert_eq!(checked_decls, unchecked_decls);

    let checked_refs: Vec<_> = checked
        .iter_references()
        .map(|e| {
            (
                e.id,
                e.reference.node,
                checked.reference_names()[e.id],
                e.reference.scope,
                e.reference.flags,
                e.reference.symbol,
            )
        })
        .collect();
    let unchecked_refs: Vec<_> = unchecked
        .iter_references()
        .map(|e| {
            (
                e.id,
                e.reference.node,
                unchecked.reference_names()[e.id],
                e.reference.scope,
                e.reference.flags,
                e.reference.symbol,
            )
        })
        .collect();
    assert_eq!(checked_refs, unchecked_refs);

    let checked_jsx: Vec<_> = checked
        .jsx_usages()
        .iter()
        .map(|u| (u.node, u.scope, u.is_fragment))
        .collect();
    let unchecked_jsx: Vec<_> = unchecked
        .jsx_usages()
        .iter()
        .map(|u| (u.node, u.scope, u.is_fragment))
        .collect();
    assert_eq!(checked_jsx, unchecked_jsx);

    for entry in checked.iter_scopes() {
        let mut checked_hoisting: Vec<_> = checked.hoisting_declarations(entry.id).collect();
        let mut unchecked_hoisting: Vec<_> = unchecked.hoisting_declarations(entry.id).collect();
        checked_hoisting.sort_unstable();
        unchecked_hoisting.sort_unstable();
        assert_eq!(checked_hoisting, unchecked_hoisting);
    }

    for entry in checked.iter_symbols() {
        let mut checked_linked: Vec<_> = checked.linked_symbols(entry.id).collect();
        let mut unchecked_linked: Vec<_> = unchecked.linked_symbols(entry.id).collect();
        checked_linked.sort_unstable();
        unchecked_linked.sort_unstable();
        assert_eq!(checked_linked, unchecked_linked);
    }
}

// The iterators and ID-based accessors expose the same records.
fn assert_indexes(ast: &Ast<'_>, semantic: &Semantic<'_>) {
    let scope_fields = |s: Scope| {
        (
            s.active,
            s.node,
            s.kind,
            s.parent,
            s.hoist_target,
            s.function_body,
            s.flags.strict,
            s.flags.arguments_barrier,
        )
    };
    for entry in semantic.iter_scopes() {
        assert_eq!(
            scope_fields(semantic.scope(entry.id)),
            scope_fields(entry.scope)
        );
    }

    let reference_fields = |r: Reference| (r.node, r.scope, r.flags, r.symbol);
    for entry in semantic.iter_references() {
        assert_eq!(
            reference_fields(semantic.reference(entry.id)),
            reference_fields(entry.reference)
        );
    }

    let declaration_fields = |d: Declaration| (d.node, d.symbol, d.scope, d.flags);
    let mut by_symbol = BTreeMap::new();
    let mut previous = 0;
    for (index, entry) in semantic.iter_declarations().enumerate() {
        assert_eq!(entry.id.index(), index);
        let declaration = semantic.declaration(entry.id);
        assert_eq!(
            declaration_fields(declaration),
            declaration_fields(entry.declaration)
        );
        let start = ast.span(declaration.node).start;
        assert!(previous <= start);
        previous = start;
        by_symbol
            .entry(declaration.symbol)
            .or_insert_with(Vec::new)
            .push(entry.id);
    }
    for entry in semantic.iter_symbols() {
        let symbol = semantic.symbol(entry.id);
        let listed = entry.symbol;
        assert_eq!(
            (symbol.name, symbol.declaration, symbol.flags),
            (listed.name, listed.declaration, listed.flags)
        );
        let expected = &by_symbol[&entry.id];
        assert_eq!(entry.symbol.declaration, expected[0]);
        let ids = semantic.declaration_ids(entry.id);
        assert_eq!(ids.len(), expected.len());
        assert!(ids.clone().eq(expected.iter().copied()));
        assert!(ids.rev().eq(expected.iter().rev().copied()));
    }
}
