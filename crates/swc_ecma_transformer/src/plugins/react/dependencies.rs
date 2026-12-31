//! A factory or fragment can be shadowed at any JSX use. Resolve the roots
//! before TypeScript elides imports or module conversion moves them.
use crate::{ModuleFormat, TransformerOptions};
use rustc_hash::FxHashSet;
use swc_next_ecma_ast::{Ast, GetSpan, Program, SetSpan, Span, SymbolId};
use swc_next_ecma_semantic::{ReferenceSpace, Semantic, SymbolFlags};

#[derive(Default)]
pub(crate) struct JsxDependencies<'o> {
    pub roots: [Option<&'o str>; 2],
    pub header_end: u32,
    pub imports: Vec<SymbolId>,
}

impl JsxDependencies<'_> {
    pub(crate) fn resolve(
        &mut self,
        options: &TransformerOptions,
        semantic: &Semantic<'_>,
    ) -> FxHashSet<SymbolId> {
        let retain = options.module.format != ModuleFormat::Preserve
            && options.jsx.as_ref().is_none_or(|jsx| jsx.preserve);
        let mut used = FxHashSet::default();
        if self.roots == [None, None] || !retain && options.typescript.is_none() {
            return used;
        }
        let [factory, fragment] = self.roots;
        for (scope, usages) in semantic.jsx_usage_groups() {
            let fragment = fragment.filter(|_| usages.iter().any(|usage| usage.is_fragment));
            for name in [factory, fragment].into_iter().flatten() {
                if let Some(symbol) = semantic.lookup(scope, name.as_bytes(), ReferenceSpace::Value)
                {
                    used.insert(symbol);
                }
            }
        }
        if retain {
            self.imports.extend(
                used.iter()
                    .copied()
                    .filter(|&symbol| semantic.symbol_flags(symbol).contains(SymbolFlags::IMPORT)),
            );
        }
        used
    }

    /// A later JSX transform must still see pragmas ahead of generated imports,
    /// temporaries and Refresh registration. Leave later comments on their input.
    pub(crate) fn preserve_header(&self, program: Program, ast: &mut Ast<'_>) {
        if self.header_end == 0 {
            return;
        }
        let anchor = Span::new(self.header_end, self.header_end);
        if let Some(first) = program.directives(ast).get_node(ast, 0) {
            if first.span(ast).is_dummy() {
                first.set_span(ast, anchor);
            }
        } else if let Some(first) = program.body(ast).get_node(ast, 0)
            && first.span(ast).is_dummy()
        {
            first.set_span(ast, anchor);
        }
    }
}
