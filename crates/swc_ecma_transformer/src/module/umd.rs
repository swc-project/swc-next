//! `cargo run --example umd`
//!
//! ```js
#![doc = include_str!("../../examples/umd/input.js")]
//! ```

use convert_case::{Case, Casing};
use std::path::Path;
use swc_next_ecma_ast::{
    BinaryOperator, DUMMY_SP, Expr, LogicalOperator, Stmt, SubRange, UnaryOperator,
};

use super::factory::Factory;
use crate::context::TransformCtx;

pub(super) fn emit(
    factory: Factory,
    filename: Option<&str>,
    ctx: &mut TransformCtx<'_, '_>,
) -> Expr {
    let export_name = filename
        .and_then(|path| Path::new(path).file_stem())
        .and_then(|name| name.to_str())
        .unwrap_or("input");
    let fallback = global_branch(&factory, &export_name.to_case(Case::Camel), ctx);
    let amd = amd_branch(&factory, fallback, ctx);
    let body = commonjs_branch(&factory, amd, ctx);
    let params = ["global", "factory"].map(|key| ctx.ast.add_utf8(key));
    let adapter = ctx.factory(params, SubRange::empty(), vec![body]);
    let test = type_test("globalThis", "object", ctx);
    let global = ctx.ident("globalThis");
    let this = ctx.ast.expr_this_expression(DUMMY_SP);
    let root = ctx
        .ast
        .expr_conditional_expression(DUMMY_SP, test, global, this);
    ctx.invoke(adapter, [root, factory.function])
}

fn commonjs_branch(factory: &Factory, alternate: Stmt, ctx: &mut TransformCtx<'_, '_>) -> Stmt {
    let test = type_test("module", "object", ctx);
    let module = ctx.ident("module");
    let test = ctx
        .ast
        .expr_logical_expression(DUMMY_SP, test, module, LogicalOperator::And);
    let module = ctx.ident("module");
    let exports = ctx.member(module, "exports");
    let test = ctx
        .ast
        .expr_logical_expression(DUMMY_SP, test, exports, LogicalOperator::And);
    let module = ctx.ident("module");
    let target = ctx.member(module, "exports");
    let mut args = Vec::new();
    if factory.exports {
        args.push(target);
    }
    for source in &factory.sources {
        let name = ctx.key_string(source.value(ctx.ast));
        let require = ctx.ident("require");
        args.push(ctx.invoke(require, [name]));
    }
    let callee = ctx.ident("factory");
    let call = ctx.invoke(callee, args);
    let value = if factory.assignment {
        ctx.assign_to(target, call)
    } else {
        call
    };
    branch(test, value, alternate, ctx)
}

fn amd_branch(factory: &Factory, alternate: Stmt, ctx: &mut TransformCtx<'_, '_>) -> Stmt {
    let test = type_test("define", "function", ctx);
    let define = ctx.ident("define");
    let amd = ctx.member(define, "amd");
    let test = ctx
        .ast
        .expr_logical_expression(DUMMY_SP, test, amd, LogicalOperator::And);
    let deps = factory.dependencies(ctx);
    let function = ctx.ident("factory");
    let define = ctx.ident("define");
    let call = ctx.invoke(define, [deps, function]);
    branch(test, call, alternate, ctx)
}

fn global_branch(factory: &Factory, export_name: &str, ctx: &mut TransformCtx<'_, '_>) -> Stmt {
    let global = ctx.ident("global");
    let name = ctx.ast.add_utf8(export_name);
    let target = ctx.property(global, name.into());
    let mut args = Vec::new();
    if factory.exports {
        let exports = ctx.object([]);
        args.push(ctx.assign_to(target, exports));
    }
    for source in &factory.sources {
        let source = ctx
            .ast
            .get_wtf8(source.value(ctx.ast))
            .as_str()
            .unwrap_or_default();
        let segment = source.rsplit('/').next().unwrap_or(source);
        let name = ctx.ast.add_utf8(&segment.to_case(Case::Camel));
        let global = ctx.ident("global");
        args.push(ctx.property(global, name.into()));
    }
    let call = ctx.ident("factory");
    let call = ctx.invoke(call, args);
    let value = if factory.assignment {
        ctx.assign_to(target, call)
    } else {
        call
    };
    let statement = ctx.statement(value);
    let body = ctx.ast.add_sub_range([statement]);
    ctx.ast.stmt_block_statement(DUMMY_SP, body)
}

fn branch(test: Expr, value: Expr, alternate: Stmt, ctx: &mut TransformCtx<'_, '_>) -> Stmt {
    let consequent = ctx.statement(value);
    let body = ctx.ast.add_sub_range([consequent]);
    let block = ctx.ast.stmt_block_statement(DUMMY_SP, body);
    ctx.ast
        .stmt_if_statement(DUMMY_SP, test, block, Some(alternate))
}

fn type_test(name: &str, kind: &str, ctx: &mut TransformCtx<'_, '_>) -> Expr {
    let object = ctx.ident(name);
    let left = ctx
        .ast
        .expr_unary_expression(DUMMY_SP, object, UnaryOperator::Typeof);
    let right = ctx.string(kind);
    ctx.ast
        .expr_binary_expression(DUMMY_SP, left, right, BinaryOperator::StrictEqual)
}
