//! `cargo run --example systemjs`
//!
//! ```js
#![doc = include_str!("../../../examples/systemjs/input.js")]
//! ```

mod hoist;
mod live;
mod setters;

use swc_next_ecma_ast::{
    AstUtf8, DUMMY_SP, DeclData, Expr, ExprData, GetSpan, Program, Stmt, SubRange,
};

use super::record::Module;
use crate::{
    Feature, TransformerOptions,
    context::{HelperKind, TransformCtx},
};

pub(super) struct System<'a> {
    export: AstUtf8,
    context: AstUtf8,
    bindings: live::Bindings<'a>,
    vars: Vec<AstUtf8>,
    lower_async: bool,
    has_await: bool,
}

impl<'a> System<'a> {
    pub(super) fn new(
        module: &Module<'_>,
        options: &TransformerOptions,
        has_await: bool,
        ctx: &mut TransformCtx<'_, 'a>,
    ) -> Self {
        Self {
            export: ctx.generate_name("_export", 2),
            context: ctx.generate_name("_context", 2),
            bindings: live::Bindings::collect(&module.exports, ctx),
            vars: Vec::new(),
            lower_async: options.should_lower(Feature::AsyncFunctions),
            has_await,
        }
    }

    pub(super) fn needs_helpers(&self, module: &Module<'_>) -> bool {
        self.has_await && self.lower_async || module.requests.iter().any(|request| request.star())
    }

    fn context_property(&self, name: &str, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        let context = ctx.read(self.context);
        ctx.member(context, name)
    }

    pub(super) fn expression(
        &mut self,
        node: Expr,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Option<Expr> {
        match ctx.ast.expr_data(node) {
            ExprData::IdentifierReference(id)
                if ctx.ast.get_utf8(id.name(ctx.ast)) == "__moduleName"
                    && ctx.reference_symbol(id.node_id()).is_none() =>
            {
                super::rewrite::expand_shorthand(ctx);
                let test = self.context_property("meta", ctx);
                let meta = self.context_property("meta", ctx);
                let url = ctx.member(meta, "url");
                let id = self.context_property("id", ctx);
                Some(
                    ctx.ast
                        .expr_conditional_expression(node.span(ctx.ast), test, url, id),
                )
            }
            ExprData::MetaProperty(meta)
                if ctx.ast.get_utf8(meta.meta(ctx.ast).name(ctx.ast)) == "import" =>
            {
                Some(self.context_property("meta", ctx))
            }
            ExprData::ImportExpression(import) if !import.sync(ctx.ast) => {
                let callee = self.context_property("import", ctx);
                let args = std::iter::once(import.source(ctx.ast)).chain(import.options(ctx.ast));
                Some(ctx.invoke(callee, args))
            }
            ExprData::AwaitExpression(await_) if ctx.in_module_scope() => {
                self.has_await = true;
                self.lower_async.then(|| {
                    ctx.ast.expr_yield_expression(
                        node.span(ctx.ast),
                        Some(await_.argument(ctx.ast)),
                        false,
                    )
                })
            }
            ExprData::AssignmentExpression(_) | ExprData::UpdateExpression(_) => {
                self.write(node, ctx)
            }
            _ => None,
        }
    }

    pub(super) fn emit(
        mut self,
        module: &Module<'_>,
        program: Program,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Expr {
        let mut body = Vec::new();
        let mut execute = Vec::new();
        let setters = self.setters(module, &mut body, ctx);
        for slot in program.body(ctx.ast).iter() {
            let stmt = ctx.ast.get_node_in_sub_range(slot);
            if let Some(decl) = stmt.as_declaration(ctx.ast) {
                match ctx.ast.decl_data(decl) {
                    DeclData::Function(_) => {
                        body.push(stmt);
                        continue;
                    }
                    DeclData::Class(class)
                        if !class.declare(ctx.ast)
                            && let Some(id) = class.id(ctx.ast) =>
                    {
                        ctx.convert_class_to_expression(class);
                        self.vars.push(id.name(ctx.ast));
                        let assign = self.initialize(id.name(ctx.ast), Expr::Class(class), ctx);
                        let statement = ctx.statement(assign);
                        execute.push(ctx.inherits_comments(statement, stmt));
                        continue;
                    }
                    _ => {}
                }
            }
            if let Some(assign) = stmt.as_ts_export_assignment(ctx.ast) {
                let publish = ctx.read(self.export);
                let call = ctx.invoke(publish, [assign.expression(ctx.ast)]);
                execute.push(ctx.statement(call));
            } else {
                execute.push(stmt);
            }
        }
        self.declarations(&mut body, ctx);
        self.instantiate(&mut body, ctx);
        let execute = self.execute(module, execute, ctx);
        let result = ctx.object([("setters", setters), ("execute", execute)]);
        body.push(ctx.ast.stmt_return_statement(DUMMY_SP, Some(result)));
        let directives = ctx.strict(program.directives(ctx.ast));
        let factory = ctx.factory([self.export, self.context], directives, body);
        let sources = module
            .requests
            .iter()
            .map(|req| Expr::StringLiteral(req.source))
            .collect();
        let deps = ctx.array(sources);
        let system = ctx.ident("System");
        let register = ctx.member(system, "register");
        let metadata = setters::metadata(module, ctx);
        ctx.invoke(register, [deps, factory].into_iter().chain(metadata))
    }

    fn execute(
        &self,
        module: &Module<'_>,
        body: Vec<Stmt>,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Expr {
        let execute = ctx.factory([], SubRange::empty(), body);
        if !self.has_await {
            return execute;
        }
        let function = execute.as_function(ctx.ast).expect("execute function");
        if !self.lower_async {
            function.set_async(ctx.ast, true);
            return execute;
        }
        function.set_generator(ctx.ast, true);
        let helper = module.helper(HelperKind::Async, ctx);
        let receiver = ctx.undefined();
        let args = ctx.array(Vec::new());
        let promise = ctx.invoke(helper, [execute, receiver, args]);
        let ret = ctx.ast.stmt_return_statement(DUMMY_SP, Some(promise));
        ctx.factory([], SubRange::empty(), vec![ret])
    }
}
