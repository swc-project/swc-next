//! A dependency setter may run many times. Update the namespace first, then
//! publish its re-exports. A side-effect-only dependency still gets a slot.
use swc_next_ecma_ast::{
    AstUtf8, DUMMY_SP, Expr, LogicalOperator, ObjectPropertyKind, PropertyKey, PropertyKind, Stmt,
    SubRange,
};

use super::System;
use crate::{
    context::{HelperKind, TransformCtx},
    module::record::{Module, Value, export_name},
};

impl System<'_> {
    pub(super) fn setters(
        &mut self,
        module: &Module<'_>,
        body: &mut Vec<Stmt>,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Expr {
        let mut reexports = vec![Vec::new(); module.requests.len()];
        for export in &module.exports {
            if let Value::Import(import) = export.value {
                reexports[import.request].push(export);
            }
        }

        let stars = self.star_publisher(module, body, ctx);
        let parameter = ctx.generate_name("_namespace", 2);
        let mut setters = Vec::new();
        for (index, request) in module.requests.iter().enumerate() {
            let mut statements = Vec::new();
            if request.referenced() {
                self.vars.push(request.binding);
                let target = ctx.read(request.binding);
                let source = ctx.read(parameter);
                let assignment = ctx.assign_to(target, source);
                statements.push(ctx.statement(assignment));
            }
            // At most two implicit imports, one factory and one fragment.
            for &(name, import) in &module.factories {
                if import.request == index {
                    self.vars.push(name);
                    let target = ctx.read(name);
                    let value = module.read(Value::Import(import), ctx);
                    let assignment = ctx.assign_to(target, value);
                    statements.push(ctx.statement(assignment));
                }
            }
            for export in &reexports[index] {
                let value = module.read(export.value, ctx);
                let call = self.publish_one(export.name, value, ctx);
                statements.push(ctx.statement(call));
            }
            if let Some(stars) = stars
                && (request.star() || module.helpers == Some(index))
            {
                let callee = ctx.read(stars);
                let call = ctx.invoke(callee, []);
                statements.push(ctx.statement(call));
            }
            let parameters = request.referenced().then_some(parameter);
            setters.push(ctx.factory(parameters, SubRange::empty(), statements));
        }
        ctx.array(setters)
    }

    fn star_publisher(
        &self,
        module: &Module<'_>,
        body: &mut Vec<Stmt>,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Option<AstUtf8> {
        let sources = module
            .requests
            .iter()
            .filter(|r| r.star())
            .map(|r| r.binding)
            .collect::<Vec<_>>();
        if sources.is_empty() {
            return None;
        }
        // The loader can link namespaces in any order. Wait for all of them
        // so a name from two wildcard sources is never published temporarily.
        let helpers = module.requests[module.helpers.expect("star helpers")].binding;
        let mut ready = ctx.read(helpers);
        let mut values = Vec::new();
        for source in sources {
            let next = ctx.read(source);
            ready = ctx
                .ast
                .expr_logical_expression(DUMMY_SP, ready, next, LogicalOperator::And);
            values.push(ctx.read(source));
        }
        let named = module
            .exports
            .iter()
            .map(|e| ctx.key_string(e.name))
            .collect();
        let excluded = ctx.array(named);
        let sources = ctx.array(values);
        let export = ctx.read(self.export);
        let helper = module.helper(HelperKind::ExportStar, ctx);
        let publish = ctx.invoke(helper, [export, sources, excluded]);
        let call = ctx.statement(publish);
        let guard = ctx.ast.stmt_if_statement(DUMMY_SP, ready, call, None);
        let update = ctx.factory([], SubRange::empty(), vec![guard]);
        let name = ctx.generate_name("_publish", 2);
        body.push(ctx.constant(name, update));
        Some(name)
    }
}

pub(super) fn metadata(module: &Module<'_>, ctx: &mut TransformCtx<'_, '_>) -> Option<Expr> {
    if module
        .requests
        .iter()
        .all(|request| request.attributes.is_empty())
    {
        return None;
    }
    let mut entries = Vec::new();
    for request in &module.requests {
        if request.attributes.is_empty() {
            entries.push(ctx.object([]));
            continue;
        }
        let mut fields = Vec::new();
        for slot in request.attributes.iter() {
            let attribute = ctx.ast.get_node_in_sub_range(slot);
            let key = export_name(attribute.key(ctx.ast), ctx.ast);
            let computed = ctx.ast.get_wtf8(key).as_bytes() == b"__proto__";
            let key = PropertyKey::Expr(ctx.key_string(key));
            let value = Expr::StringLiteral(attribute.value(ctx.ast));
            let field = ctx.ast.object_property(
                DUMMY_SP,
                key,
                value,
                PropertyKind::Init,
                false,
                false,
                computed,
            );
            fields.push(ObjectPropertyKind::ObjectProperty(field));
        }
        let fields = ctx.ast.add_sub_range(fields);
        let object = ctx.ast.expr_object_expression(DUMMY_SP, fields);
        entries.push(ctx.object([("assert", object)]));
    }
    Some(ctx.array(entries))
}
