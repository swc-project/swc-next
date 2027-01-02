use std::collections::BTreeMap;

use super::options::TestOptions;
use serde::Serialize;
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Ast, ScopeId};
use swc_next_ecma_parser::{NoTokenParserConfig, Parser};
use swc_next_ecma_semantic::{
    AnalyzeOptions, Declaration, Reference, Semantic, SymbolFlags, check_syntax, scope::Scope,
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
    let scope_fields = |semantic: &Semantic<'_>, id: ScopeId, s: Scope| {
        (
            s.node,
            s.kind,
            s.parent,
            semantic.scope_hoist_target(id),
            semantic.scope_function_body(id),
            s.flags,
        )
    };
    let checked_scopes: Vec<_> = checked
        .scopes()
        .iter_enumerated()
        .map(|(id, &scope)| (id, scope_fields(checked, id, scope)))
        .collect();
    let unchecked_scopes: Vec<_> = unchecked
        .scopes()
        .iter_enumerated()
        .map(|(id, &scope)| (id, scope_fields(unchecked, id, scope)))
        .collect();
    assert_eq!(checked_scopes, unchecked_scopes);

    let checked_symbols: Vec<_> = checked
        .symbol_ids()
        .map(|id| {
            (
                id,
                checked.symbol_name(id),
                checked.symbol_flags(id),
                checked.symbol_declaration(id),
            )
        })
        .collect();
    let unchecked_symbols: Vec<_> = unchecked
        .symbol_ids()
        .map(|id| {
            (
                id,
                unchecked.symbol_name(id),
                unchecked.symbol_flags(id),
                unchecked.symbol_declaration(id),
            )
        })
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

    for (id, _) in checked.scopes().iter_enumerated() {
        let mut checked_hoisting: Vec<_> = checked.hoisting_declarations(id).collect();
        let mut unchecked_hoisting: Vec<_> = unchecked.hoisting_declarations(id).collect();
        checked_hoisting.sort_unstable();
        unchecked_hoisting.sort_unstable();
        assert_eq!(checked_hoisting, unchecked_hoisting);
    }

    for id in checked.symbol_ids() {
        let mut checked_linked: Vec<_> = checked.linked_symbols(id).collect();
        let mut unchecked_linked: Vec<_> = unchecked.linked_symbols(id).collect();
        checked_linked.sort_unstable();
        unchecked_linked.sort_unstable();
        assert_eq!(checked_linked, unchecked_linked);
    }
}

// The iterators and ID-based accessors expose the same records.
fn assert_indexes(ast: &Ast<'_>, semantic: &Semantic<'_>) {
    let scope_fields = |s: Scope| (s.node, s.kind, s.parent, s.flags);
    for (id, &scope) in semantic.scopes().iter_enumerated() {
        assert_eq!(scope_fields(semantic.scope(id)), scope_fields(scope));
    }

    let reference_fields = |r: Reference| (r.node, r.scope, r.flags, r.symbol);
    let mut extra = semantic.additional_name_references().peekable();
    for entry in semantic.iter_references() {
        if let Some(member) = semantic.ts_const_enum_read(entry.id) {
            assert_eq!(member.object(ast).node_id(), entry.reference.node);
            assert!(!member.computed(ast));
            assert!(!member.optional(ast));
            assert!(entry.reference.flags.is_read());
            let symbol = entry.reference.symbol.unwrap();
            assert!(
                semantic
                    .symbol_flags(symbol)
                    .contains(SymbolFlags::CONST_ENUM)
            );
        }
        assert_eq!(
            reference_fields(semantic.reference(entry.id)),
            reference_fields(entry.reference)
        );
        if extra.next_if_eq(&entry.id).is_none() {
            let symbol = entry.reference.symbol.unwrap();
            assert_eq!(
                ast.get_utf8(semantic.reference_names()[entry.id])
                    .as_bytes(),
                ast.get_wtf8(semantic.symbol_name(symbol)).as_bytes()
            );
        }
    }
    assert!(extra.next().is_none());

    let mut members = semantic.ts_enum_member_symbols().collect::<Vec<_>>();
    members.sort_unstable();
    let expected = semantic
        .symbol_ids()
        .filter(|&id| semantic.symbol_flags(id).contains(SymbolFlags::ENUM_MEMBER));
    assert!(members.into_iter().eq(expected));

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
    for id in semantic.symbol_ids() {
        let expected = &by_symbol[&id];
        assert_eq!(semantic.symbol_declaration(id), expected[0]);
        let ids = semantic.declaration_ids(id);
        assert_eq!(ids.len(), expected.len());
        assert!(ids.clone().eq(expected.iter().copied()));
        assert!(ids.rev().eq(expected.iter().rev().copied()));
    }
}
