use super::super::JsxImportOptions;
use crate::plugins::react::pragma::{PragmaKind, pragmas};
use rustc_hash::FxHashSet;
use swc_next_ecma_ast::{Ast, Program, SymbolId};
use swc_next_ecma_semantic::{ReferenceSpace, Semantic};

pub(in crate::plugins::typescript) fn dependencies(
    program: Program,
    ast: &Ast<'_>,
    semantic: &Semantic<'_>,
    options: &JsxImportOptions,
    roots: Option<[Option<&str>; 2]>,
) -> FxHashSet<SymbolId> {
    if semantic.jsx_usages().is_empty() {
        return FxHashSet::default();
    }
    // When JSX is lowered, consume exactly the factories the runtime will emit.
    // Preserved JSX instead uses the configured factories and file pragmas.
    if let Some(roots) = roots {
        return resolved_dependencies(semantic, roots);
    }
    let mut automatic = false;
    let mut pragma = options.pragma.as_deref().unwrap_or("React.createElement");
    let mut fragment = options.pragma_frag.as_deref().unwrap_or("React.Fragment");
    for (kind, value) in pragmas(program, ast) {
        match kind {
            PragmaKind::Jsx => pragma = value,
            PragmaKind::Fragment => fragment = value,
            PragmaKind::Runtime => match value {
                "automatic" => automatic = true,
                "classic" => automatic = false,
                _ => {}
            },
            PragmaKind::ImportSource => {}
        }
    }
    if automatic {
        return FxHashSet::default();
    }
    fn root(name: &str) -> Option<&str> {
        name.split('.').next()
    }
    resolved_dependencies(semantic, [root(pragma), root(fragment)])
}

fn resolved_dependencies(
    semantic: &Semantic<'_>,
    [factory, fragment]: [Option<&str>; 2],
) -> FxHashSet<SymbolId> {
    let mut dependencies = FxHashSet::default();
    if factory.is_none() && fragment.is_none() {
        return dependencies;
    }
    for (scope, usages) in semantic.jsx_usage_groups() {
        if let Some(factory) = factory
            && let Some(symbol) = semantic.lookup(scope, factory.as_bytes(), ReferenceSpace::Value)
        {
            dependencies.insert(symbol);
        }
        if let Some(fragment) = fragment
            && usages.iter().any(|usage| usage.is_fragment)
            && let Some(symbol) = semantic.lookup(scope, fragment.as_bytes(), ReferenceSpace::Value)
        {
            dependencies.insert(symbol);
        }
    }
    dependencies
}
