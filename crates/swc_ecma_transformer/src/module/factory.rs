//! AMD and UMD share the same dependency order, factory body and exports.
use swc_next_ecma_ast::{Ast, DUMMY_SP, Expr, GetSpan, Program, Span, StringLiteral, SubRange};

use super::{ModuleFormat, record::Module};
use crate::context::{HelperKind, TransformCtx};

pub(super) struct Factory {
    pub exports: bool,
    pub assignment: bool,
    pub loader: bool,
    pub meta: bool,
    pub sources: Vec<StringLiteral>,
    pub function: Expr,
}

impl Factory {
    pub fn new(module: &Module<'_>, program: Program, ctx: &mut TransformCtx<'_, '_>) -> Self {
        let amd = module.options.format == ModuleFormat::Amd;
        let mut params = Vec::new();
        let mut body = Vec::new();
        let mut sources = Vec::new();
        let loader = amd.then(|| {
            // Preserve ambient require() while avoiding any user binding
            // declared in the same scope as the factory parameters.
            let name = if ctx
                .semantic()
                .binding(ctx.program_scope(), b"require")
                .is_some()
            {
                ctx.generate_name("_load", 2)
            } else {
                ctx.ast.add_utf8("require")
            };
            params.push(name);
            name
        });
        let exports = (module.has_syntax && !module.assignment).then(|| {
            let exports = ctx.generate_name("_exports", 2);
            params.push(exports);
            module.export_getters(exports, &mut body, ctx);
            exports
        });
        let meta = (amd && module.meta.is_some()).then(|| {
            let name = ctx.generate_name("_module", 2);
            params.push(name);
            name
        });
        for request in module.dependencies() {
            sources.push(request.source);
            let raw = request.raw.unwrap_or(request.binding);
            params.push(raw);
            if request.interop.wraps() {
                let read = ctx.read(raw);
                let value = module.interop(request, read, ctx);
                if request.raw.is_some() {
                    body.push(ctx.constant(request.binding, value));
                } else {
                    let target = ctx.read(request.binding);
                    let assignment = ctx.assign_to(target, value);
                    body.push(ctx.statement(assignment));
                }
            }
        }
        module.bind_factories(&mut body, ctx);
        if let Some(exports) = exports {
            module.export_dependencies(exports, &mut body, ctx);
        }
        if let (Some(alias), Some(loader)) = (module.loader, loader) {
            let require = ctx.read(loader);
            body.push(ctx.constant(alias, require));
        }
        if let Some(alias) = module.meta {
            let helper = module.helper(HelperKind::ModuleMeta, ctx);
            let args = loader
                .into_iter()
                .chain(meta)
                .map(|id| ctx.read(id))
                .collect::<Vec<_>>();
            let value = ctx.invoke(helper, args);
            body.push(ctx.constant(alias, value));
        }
        let mut returned = None;
        for slot in program.body(ctx.ast).iter() {
            let stmt = ctx.ast.get_node_in_sub_range(slot);
            if let Some(assign) = stmt.as_ts_export_assignment(ctx.ast) {
                returned = Some(assign.expression(ctx.ast));
            } else {
                body.push(stmt);
            }
        }
        if let Some(value) = returned {
            body.push(ctx.ast.stmt_return_statement(DUMMY_SP, Some(value)));
        }
        let directives = ctx.strict(program.directives(ctx.ast));
        let function = ctx.factory(params, directives, body);
        Self {
            exports: exports.is_some(),
            assignment: module.assignment,
            loader: amd,
            meta: meta.is_some(),
            sources,
            function,
        }
    }

    pub fn dependencies(&self, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        let mut names = Vec::with_capacity(self.sources.len() + 3);
        if self.loader {
            names.push(ctx.string("require"));
        }
        if self.exports {
            names.push(ctx.string("exports"));
        }
        if self.meta {
            names.push(ctx.string("module"));
        }
        names.extend(self.sources.iter().copied().map(Expr::StringLiteral));
        ctx.array(names)
    }
}

pub(super) fn start(program: Program, ast: &Ast<'_>) -> u32 {
    program
        .directives(ast)
        .iter()
        .next()
        .map(|id| ast.get_node_in_sub_range(id).span(ast).start)
        .or_else(|| {
            program
                .body(ast)
                .iter()
                .map(|id| ast.get_node_in_sub_range(id).span(ast))
                .find(|span| *span != DUMMY_SP)
                .map(|span| span.start)
        })
        .unwrap_or_else(|| program.span(ast).end)
}

pub(super) fn wrap(program: Program, start: u32, expression: Expr, ctx: &mut TransformCtx<'_, '_>) {
    let span = Span::new(start, program.span(ctx.ast).end);
    let stmt = ctx.ast.stmt_expression_statement(span, expression);
    let body = ctx.ast.add_sub_range([stmt]);
    program.set_body(ctx.ast, body);
    program.set_directives(ctx.ast, SubRange::empty());
}
