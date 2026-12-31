//! `cargo run --example react_pure`
//!
//! ```js
#![doc = include_str!("../../../examples/react_pure/input.js")]
//! ```

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    Ast, CallExpression, Expr, ImportDeclarationSpecifierData, ImportOrExportKind,
    ModuleExportNameData, Program, SymbolId,
};
use swc_next_ecma_semantic::Semantic;

use crate::context::TransformCtx;

#[derive(Clone, Copy)]
enum Api {
    React,
    ReactDom,
    Function,
}

impl Api {
    fn is_pure(self, name: &str) -> bool {
        match self {
            Self::React => matches!(
                name,
                "cloneElement"
                    | "createContext"
                    | "createElement"
                    | "createFactory"
                    | "createRef"
                    | "forwardRef"
                    | "isValidElement"
                    | "memo"
                    | "lazy"
            ),
            Self::ReactDom => name == "createPortal",
            Self::Function => false,
        }
    }
}

/// Only imported APIs have known effects. Track the binding so an alias
/// works and a local variable with the same name stays untouched.
#[derive(Default)]
pub(super) struct PureCalls(FxHashMap<SymbolId, Api>);

impl PureCalls {
    pub(super) fn collect(program: Program, ast: &Ast<'_>, semantic: &Semantic<'_>) -> Self {
        let mut calls = Self::default();
        for slot in program.body(ast).iter() {
            let Some(import) = ast.get_node_in_sub_range(slot).as_import_declaration(ast) else {
                continue;
            };
            if import.import_kind(ast) == ImportOrExportKind::Type {
                continue;
            }
            let api = match ast.get_wtf8(import.source(ast).value(ast)).as_str() {
                Some("react") => Api::React,
                Some("react-dom") => Api::ReactDom,
                _ => continue,
            };
            for slot in import.specifiers(ast).iter() {
                let specifier = ast.get_node_in_sub_range(slot);
                let (local, binding) = match ast.import_declaration_specifier_data(specifier) {
                    ImportDeclarationSpecifierData::ImportSpecifier(named) => {
                        if named.import_kind(ast) == ImportOrExportKind::Type {
                            continue;
                        }
                        let name = match ast.module_export_name_data(named.imported(ast)) {
                            ModuleExportNameData::IdentifierName(id) => ast.get_utf8(id.name(ast)),
                            ModuleExportNameData::StringLiteral(lit) => {
                                let Some(name) = ast.get_wtf8(lit.value(ast)).as_str() else {
                                    continue;
                                };
                                name
                            }
                        };
                        let binding = match name {
                            "default" => api,
                            _ if api.is_pure(name) => Api::Function,
                            _ => continue,
                        };
                        (named.local(ast), binding)
                    }
                    ImportDeclarationSpecifierData::ImportDefaultSpecifier(default) => {
                        (default.local(ast), api)
                    }
                    ImportDeclarationSpecifierData::ImportNamespaceSpecifier(namespace) => {
                        (namespace.local(ast), api)
                    }
                };
                if let Some(symbol) = semantic.symbol_of(local.node_id()) {
                    calls.0.insert(symbol, binding);
                }
            }
        }
        calls
    }

    fn api(&self, expr: Expr, ctx: &TransformCtx<'_, '_>) -> Option<Api> {
        let id = expr.as_identifier_reference(ctx.ast)?;
        let symbol = ctx.reference_symbol(id.node_id())?;
        self.0.get(&symbol).copied()
    }

    pub(super) fn annotate(&self, call: CallExpression, ctx: &mut TransformCtx<'_, '_>) {
        if self.0.is_empty() || call.optional(ctx.ast) || call.pure(ctx.ast) {
            return;
        }
        let callee = call.callee(ctx.ast);
        let pure = if let Some(member) = callee.as_member_expression(ctx.ast) {
            if member.computed(ctx.ast) || member.optional(ctx.ast) {
                return;
            }
            let Some(api) = self.api(member.object(ctx.ast), ctx) else {
                return;
            };
            member
                .property(ctx.ast)
                .as_identifier_name(ctx.ast)
                .is_some_and(|id| api.is_pure(ctx.ast.get_utf8(id.name(ctx.ast))))
        } else {
            matches!(self.api(callee, ctx), Some(Api::Function))
        };
        if pure {
            call.set_pure(ctx.ast, true);
        }
    }
}
