//! Top-level bindings used only when a host can split an ECMAScript module.
use std::ops::Range;

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    Ast, BindingIdentifier, Class, ExportNamedDeclaration, Expr, Function, GetSpan, NodeId,
    NodeKindData, PropertyKey, Visit, VisitWith,
};

use crate::ParseReturn;

/// The result of checking a possible module boundary for a host grammar.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModuleStatus {
    Complete,
    Incomplete,
    UnresolvedExport,
}

// Only visit binding positions. In particular, skip computed keys,
// initializers, function parameters and class bodies.
struct BindingVisitor<'s, 'a, B> {
    ast: &'s Ast<'a, B>,
    add: &'s mut dyn FnMut(&'a str),
}

impl<'a, B> Visit<'a, B> for BindingVisitor<'_, 'a, B> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a, B> {
        self.ast
    }

    fn visit_binding_identifier(&mut self, id: BindingIdentifier<B>) {
        (self.add)(self.ast.get_utf8(id.name(self.ast)));
    }

    fn visit_expr(&mut self, _: Expr<B>) {}
    fn visit_property_key(&mut self, _: PropertyKey<B>) {}

    fn visit_class(&mut self, node: Class<B>) {
        node.id(self.ast).visit_with(self);
    }

    fn visit_function(&mut self, node: Function<B>) {
        node.id(self.ast).visit_with(self);
    }
}

impl<'a> ParseReturn<'a> {
    /// Report local names introduced by static imports to a host grammar.
    #[doc(hidden)]
    pub fn import_bindings(&self, add: &mut dyn FnMut(&'a str)) {
        self.ast.with(|ast| {
            let mut bindings = BindingVisitor { ast, add };
            for id in ast.root_program().body(ast).iter() {
                if let Some(import) = ast.get_node_in_sub_range(id).as_import_declaration(ast) {
                    import.visit_with(&mut bindings);
                }
            }
        });
    }
}

#[derive(Default)]
pub(super) struct Bindings<'a> {
    names: FxHashMap<&'a str, u32>,
    pub exports: Vec<ExportNamedDeclaration>,
}

impl<'a> Bindings<'a> {
    // The parser's top-level statement buffer still contains earlier
    // declarations even if a later statement runs into host syntax.
    pub fn new(ast: &Ast<'a>, previous: &[NodeId]) -> Self {
        let mut bindings = Self::default();
        for &node in previous {
            bindings.declare(ast, node);
        }
        bindings
    }

    pub fn declare(&mut self, ast: &Ast<'a>, node: NodeId) {
        let mut visitor = BindingVisitor {
            ast,
            add: &mut |name| {
                self.names.entry(name).or_insert_with(|| ast.span(node).end);
            },
        };
        match ast.kind_data(node) {
            NodeKindData::ImportDeclaration(node) => node.visit_with(&mut visitor),
            NodeKindData::ExportNamedDeclaration(node) => {
                node.declaration(ast).visit_with(&mut visitor)
            }
            NodeKindData::ExportDefaultDeclaration(node) => {
                node.declaration(ast).visit_with(&mut visitor)
            }
            NodeKindData::VariableDeclaration(node) => node.visit_with(&mut visitor),
            NodeKindData::Class(node) => node.visit_with(&mut visitor),
            NodeKindData::Function(node) => node.visit_with(&mut visitor),
            _ => {}
        }
    }

    // A named export can stop before a following `from` only if all its
    // local names are already available. A later declaration can also
    // satisfy a forward export, but only for prefixes that include it.
    pub fn filter(
        self,
        ast: &Ast<'_>,
        prefixes: &mut [Range<u32>],
        is_bound: &mut dyn FnMut(&str) -> bool,
    ) -> bool {
        let mut pending = prefixes.iter_mut().peekable();
        for export in self.exports {
            let mut required = 0;
            for id in export.specifiers(ast).iter() {
                let local = ast.get_node_in_sub_range(id).local(ast);
                let Some(ident) = local.as_identifier_name(ast) else {
                    required = u32::MAX;
                    break;
                };
                let name = ast.get_utf8(ident.name(ast));
                if let Some(&end) = self.names.get(name) {
                    required = required.max(end);
                } else if !is_bound(name) {
                    required = u32::MAX;
                    break;
                }
            }
            if let Some(source) = export.source(ast) {
                required = required.min(source.span(ast).end);
            }
            while pending
                .next_if(|p| p.end < export.span(ast).start)
                .is_some()
            {}
            while let Some(p) = pending.next_if(|p| p.end < required) {
                p.start = p.end;
            }
            if required == u32::MAX {
                return true;
            }
        }
        false
    }
}
