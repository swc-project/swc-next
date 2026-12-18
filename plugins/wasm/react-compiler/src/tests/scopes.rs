use react_compiler_ast::scope::{
    BindingData, BindingId, BindingKind, ImportBindingData, ImportBindingKind, ScopeInfo, ScopeKind,
};
use rustc_hash::FxHashMap;

use super::*;

// Locate bindings in the compiler's exported reference table; offsets only
// identify the test sites, not the keys used by the adapter.
struct Bindings<'a> {
    source: &'a str,
    info: ScopeInfo,
    sites: FxHashMap<usize, BindingId>,
}

fn bindings(source: &str) -> Bindings<'_> {
    let arena = Allocator::new();
    let ctx = parse(&arena, source);
    let model = swc_next_ecma_semantic::analyze(&ctx, Default::default()).semantic;
    // SAFETY: the semantic model and its node IDs belong to this AST.
    let ast = unsafe { model.ctx().ast() };
    let info = scope::scope_info(ast, model.semantic());
    let sites = info
        .ref_node_id_to_binding
        .iter()
        .map(|(&node, &binding)| (ast.span(node.into()).start as usize, binding))
        .collect();
    Bindings {
        source,
        info,
        sites,
    }
}

impl Bindings<'_> {
    fn at(&self, marker: &str) -> &BindingData {
        let offset = self.source.find(marker).unwrap();
        &self.info.bindings[self.sites[&offset].0 as usize]
    }

    fn import(&self, local: &str) -> &ImportBindingData {
        let id = self
            .info
            .get_binding(self.info.program_scope, local)
            .unwrap();
        let binding = &self.info.bindings[id.0 as usize];
        assert!(matches!(binding.kind, BindingKind::Module));
        binding.import.as_ref().unwrap()
    }
}

#[test]
fn module_bindings() {
    let b = bindings("import React from 'react';");
    let react = b.import("React");
    assert!(matches!(react.kind, ImportBindingKind::Default));
    assert_eq!(react.source, "react");
    assert!(react.imported.is_none());

    let b = bindings("import { useState as state } from 'react';");
    let state = b.import("state");
    assert!(matches!(state.kind, ImportBindingKind::Named));
    assert_eq!(state.source, "react");
    assert_eq!(state.imported.as_deref(), Some("useState"));

    let b = bindings("import * as Utils from './utils';");
    let utils = b.import("Utils");
    assert!(matches!(utils.kind, ImportBindingKind::Namespace));
    assert_eq!(utils.source, "./utils");
    assert!(utils.imported.is_none());

    let b = bindings("import lib = require('lib');\nlib.run();");
    let lib = b.at("lib =");
    assert!(matches!(lib.kind, BindingKind::Module));
    assert_eq!(lib.scope, b.info.program_scope);
    assert_eq!(b.at("lib.run").id, lib.id);

    let b = bindings("export default function App() { return App; }");
    let app = b.at("App()");
    assert!(matches!(app.kind, BindingKind::Hoisted));
    assert_eq!(app.scope, b.info.program_scope);
    assert_eq!(b.at("export default").id, app.id);
    assert_eq!(b.at("App;").id, app.id);
}

#[test]
fn declaration_bindings() {
    let b = bindings("function read() { var x = 1; var x; return x; }");
    let first = b.at("x = 1");
    assert!(matches!(first.kind, BindingKind::Var));
    assert_eq!(b.at("x; return").id, first.id);
    assert_eq!(b.at("x; }").id, first.id);

    let b = bindings("declare enum Status { Ready }\nconst value = Status.Ready;");
    let status = b.at("Status {");
    assert!(matches!(status.kind, BindingKind::Local));
    assert_eq!(b.at("Status.Ready").id, status.id);

    let b = bindings("namespace N { export const hidden = 1; }");
    assert_ne!(b.at("hidden =").scope, b.info.program_scope);
    assert!(b.info.get_binding(b.info.program_scope, "hidden").is_none());
}

#[test]
fn shadowing() {
    let source =
        "function useValue(x = fallback) { var fallback = 0; return x; }\nconst fallback = 1;";
    let b = bindings(source);
    assert_eq!(b.at("fallback)").id, b.at("fallback = 1").id);
    assert_ne!(b.at("fallback)").id, b.at("fallback = 0").id);

    let b = bindings("const fn = function render(render = render) { return render; };");
    let param = b.at("render =");
    assert!(matches!(param.kind, BindingKind::Param));
    assert_ne!(b.at("render(render").id, param.id);
    assert_eq!(b.at("render)").id, param.id);
    assert_eq!(b.at("render;").id, param.id);

    let source = "try {} catch ({ [key]: value }) { const key = 'inner'; log(value); }\nconst key = 'outer';";
    let b = bindings(source);
    assert_eq!(b.at("key]").id, b.at("key = 'outer'").id);
    assert_ne!(b.at("key]").id, b.at("key = 'inner'").id);
    let caught = b.at("value }");
    assert!(matches!(
        b.info.scopes[caught.scope.0 as usize].kind,
        ScopeKind::Catch
    ));
    assert!(matches!(caught.kind, BindingKind::Let));
    assert_eq!(b.at("value)").id, caught.id);

    let source = "const x = 1;\nclass C { static { var x = 2; } }\nfunction App() { return x; }";
    let b = bindings(source);
    let local = b.at("x = 2");
    assert!(matches!(local.kind, BindingKind::Var));
    assert!(matches!(
        b.info.scopes[local.scope.0 as usize].kind,
        ScopeKind::Class
    ));
    assert_eq!(b.at("x;").id, b.at("x = 1").id);
    assert_ne!(b.at("x;").id, local.id);
}
