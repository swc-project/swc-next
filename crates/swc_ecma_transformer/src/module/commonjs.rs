//! `cargo run --example commonjs`
//!
//! ```js
#![doc = include_str!("../../examples/commonjs/input.js")]
//! ```

use swc_next_ecma_ast::{AstUtf8, AstWtf8, DUMMY_SP, Expr, Program, Stmt};

use super::{
    ImportInterop,
    record::{Interop, Module, Request, Value},
};
use crate::{
    Assumptions,
    context::{HelperKind, TransformCtx},
};

pub(super) fn emit(module: Module<'_>, program: Program, ctx: &mut TransformCtx<'_, '_>) {
    let directives = ctx.strict(program.directives(ctx.ast));
    program.set_directives(ctx.ast, directives);
    let mut output = Vec::new();
    let exports = ctx.ast.add_utf8("exports");
    module.export_getters(exports, &mut output, ctx);
    for request in module.dependencies() {
        let require = ctx.ident("require");
        let source = Expr::StringLiteral(request.source);
        let load = ctx.invoke(require, [source]);
        let value = module.interop(request, load, ctx);
        if request.referenced() {
            output.push(ctx.constant(request.binding, value));
        } else {
            output.push(ctx.statement(value));
        }
    }
    module.bind_factories(&mut output, ctx);
    module.export_dependencies(exports, &mut output, ctx);
    if let Some(name) = module.loader {
        let require = ctx.ident("require");
        output.push(ctx.constant(name, require));
    }
    if let Some(name) = module.meta {
        let callee = module.helper(HelperKind::ModuleMeta, ctx);
        let args = ["require", "module", "__filename", "__dirname"].map(|name| ctx.ident(name));
        let value = ctx.invoke(callee, args);
        output.push(ctx.constant(name, value));
    }
    for slot in program.body(ctx.ast).iter() {
        let stmt = ctx.ast.get_node_in_sub_range(slot);
        if let Some(assignment) = stmt.as_ts_export_assignment(ctx.ast) {
            let module = ctx.ident("module");
            let target = ctx.member(module, "exports");
            let value = ctx.assign_to(target, assignment.expression(ctx.ast));
            output.push(ctx.statement(value));
        } else {
            output.push(stmt);
        }
    }
    let body = ctx.ast.add_sub_range(output);
    program.set_body(ctx.ast, body);
}

impl Module<'_> {
    pub(super) fn export_getters(
        &self,
        exports: AstUtf8,
        output: &mut Vec<Stmt>,
        ctx: &mut TransformCtx<'_, '_>,
    ) {
        if !self.has_syntax || self.assignment {
            return;
        }
        if self.options.interop != ImportInterop::None
            && !self
                .exports
                .iter()
                .any(|e| ctx.ast.get_wtf8(e.name).as_bytes() == b"__esModule")
        {
            let flag = ctx.ast.expr_boolean_literal(DUMMY_SP, true);
            let marker = ctx.ast.add_utf8("__esModule");
            if self
                .assumptions
                .contains(Assumptions::ENUMERABLE_MODULE_META)
            {
                output.push(assign(exports, marker.into(), flag, ctx));
            } else {
                let descriptor = ctx.object([("value", flag)]);
                output.push(define(exports, marker.into(), descriptor, ctx));
            }
        }
        let constant = self.assumptions.contains(Assumptions::CONSTANT_REEXPORTS);
        let partial = !self
            .assumptions
            .contains(Assumptions::NO_INCOMPLETE_NS_IMPORT_DETECTION);
        for export in &self.exports {
            if constant && matches!(export.value, Value::Import(_)) {
                // A cycle can observe the export names before require returns.
                // Define __proto__ as an own property before any assignment.
                if ctx.ast.get_wtf8(export.name).as_bytes() == b"__proto__" {
                    let flags = ["configurable", "enumerable", "writable"]
                        .map(|key| (key, ctx.ast.expr_boolean_literal(DUMMY_SP, true)));
                    let descriptor = ctx.object(flags);
                    output.push(define(exports, export.name, descriptor, ctx));
                } else if partial {
                    let undefined = ctx.undefined();
                    output.push(assign(exports, export.name, undefined, ctx));
                }
                continue;
            }
            // Node recognizes getters written as function expressions when
            // exposing named CommonJS exports to an ES module.
            let value = self.read(export.value, ctx);
            let ret = ctx.ast.stmt_return_statement(DUMMY_SP, Some(value));
            let getter = ctx.factory([], swc_next_ecma_ast::SubRange::empty(), vec![ret]);
            let enumerable = ctx.ast.expr_boolean_literal(DUMMY_SP, true);
            let descriptor = ctx.object([("enumerable", enumerable), ("get", getter)]);
            output.push(define(exports, export.name, descriptor, ctx));
        }
    }

    /// Re-exports assumed constant can be read once, after dependency
    /// initialization. Publish them before wildcard exports resolve collisions.
    pub(super) fn export_dependencies(
        &self,
        exports: AstUtf8,
        output: &mut Vec<Stmt>,
        ctx: &mut TransformCtx<'_, '_>,
    ) {
        let constant = self.assumptions.contains(Assumptions::CONSTANT_REEXPORTS);
        if constant && !self.assignment {
            for export in &self.exports {
                if matches!(export.value, Value::Import(_)) {
                    let value = self.read(export.value, ctx);
                    output.push(assign(exports, export.name, value, ctx));
                }
            }
        }
        let sources = self
            .dependencies()
            .filter(|r| r.star())
            .map(|r| ctx.read(r.binding))
            .collect::<Vec<_>>();
        if !sources.is_empty() {
            let helper = self.helper(HelperKind::ExportStar, ctx);
            let sources = ctx.array(sources);
            let target = ctx.read(exports);
            let call = if constant {
                let explicit = ctx.undefined();
                let copy = ctx.ast.expr_boolean_literal(DUMMY_SP, true);
                ctx.invoke(helper, [target, sources, explicit, copy])
            } else {
                ctx.invoke(helper, [target, sources])
            };
            output.push(ctx.statement(call));
        }
    }

    pub(super) fn interop(
        &self,
        request: &Request,
        value: Expr,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Expr {
        match request.interop {
            Interop::None | Interop::NodeDefault => value,
            Interop::BabelDefault => {
                let helper = self.helper(HelperKind::ModuleDefault, ctx);
                ctx.invoke(helper, [value])
            }
            Interop::Namespace => {
                let helper = self.helper(HelperKind::ModuleNamespace, ctx);
                let node = ctx
                    .ast
                    .expr_boolean_literal(DUMMY_SP, self.options.interop == ImportInterop::Node);
                ctx.invoke(helper, [value, node])
            }
        }
    }
}

fn assign(exports: AstUtf8, key: AstWtf8, value: Expr, ctx: &mut TransformCtx<'_, '_>) -> Stmt {
    let object = ctx.read(exports);
    let target = ctx.property(object, key);
    let write = ctx.assign_to(target, value);
    ctx.statement(write)
}

fn define(
    exports: AstUtf8,
    key: AstWtf8,
    descriptor: Expr,
    ctx: &mut TransformCtx<'_, '_>,
) -> Stmt {
    let object = ctx.ident("Object");
    let callee = ctx.member(object, "defineProperty");
    let target = ctx.read(exports);
    let key = ctx.key_string(key);
    let call = ctx.invoke(callee, [target, key, descriptor]);
    ctx.statement(call)
}
