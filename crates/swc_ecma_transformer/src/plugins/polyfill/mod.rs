//! Resolve runtime requirements independently of syntax features. The driver
//! collects uses while visiting expressions, then emits dependencies before
//! the module backend consumes the program.

use std::collections::BTreeSet;
use swc_next_ecma_ast::{
    Argument, ArgumentData, DUMMY_SP, Expr, ImportOrExportKind, Program, Stmt, SubRange,
};

use crate::context::TransformCtx;
use options::{Id, module_id};
pub use options::{PolyfillMode, PolyfillOptions};
pub(crate) use usage::Usage;

mod options;
mod tables;
mod usage;

#[cfg(feature = "checks")]
pub(crate) fn checks(checks: &mut crate::checks::Checks<'_>) {
    use swc_next_ecma_ast::{NodeKind, NodeKindData};

    if !checks
        .options
        .polyfill
        .as_ref()
        .is_some_and(|options| options.mode == PolyfillMode::Entry)
    {
        return;
    }
    checks.reject(
        "Polyfill entry",
        &[NodeKind::ImportDeclaration],
        |ast, node, _| {
            let NodeKindData::ImportDeclaration(import) = node else {
                return false;
            };
            if !import.specifiers(ast).is_empty()
                || !import.attributes(ast).is_empty()
                || import.phase(ast).is_some()
            {
                return false;
            }
            let Some(source) = ast.get_wtf8(import.source(ast).value(ast)).as_str() else {
                return false;
            };
            let source = source.strip_suffix(".js").unwrap_or(source);
            let source = source.strip_suffix("/index").unwrap_or(source);
            !source.starts_with("core-js/modules/") && entry_modules(source).is_some()
        },
    );
}

fn entry_modules(name: &str) -> Option<&'static [Id]> {
    let index = tables::ENTRIES
        .binary_search_by_key(&name, |key| key.0)
        .ok()?;
    Some(tables::LISTS[usize::from(tables::ENTRIES[index].1)])
}

impl PolyfillOptions {
    pub(crate) fn usage(&self) -> Option<Usage> {
        (self.mode == PolyfillMode::Usage && !self.mapping.is_empty()).then(Usage::default)
    }

    fn select(&self, dependencies: impl IntoIterator<Item = Id>) -> BTreeSet<Id> {
        let mut required: BTreeSet<_> = dependencies
            .into_iter()
            .filter_map(|id| self.mapping.get(usize::from(id)).copied().flatten())
            .collect();
        // Some entry points contain both the proposal and its final name.
        for id in required.iter().copied().collect::<Vec<_>>() {
            if let Some(suffix) = tables::MODULES[usize::from(id)].0.strip_prefix("esnext.")
                && let Some(stable) = module_id(&format!("es.{suffix}"))
                && required.contains(&stable)
            {
                required.remove(&id);
            }
        }
        required
    }
}

/// `cargo run --example polyfill_entry`
///
/// ```js
#[doc = include_str!("../../../examples/polyfill_entry/input.js")]
/// ```
pub(crate) fn finish(
    options: &PolyfillOptions,
    usage: Option<Usage>,
    program: Program,
    ctx: &mut TransformCtx<'_, '_>,
) {
    let body = program.body(ctx.ast);
    let mut required = options.include.clone();
    if let Some(usage) = usage {
        required.extend(options.select(usage.modules));
    }
    let entry = options.mode == PolyfillMode::Entry;
    if !entry && required.is_empty() {
        return;
    }
    let mut expanded = Vec::new();
    let mut emitted = BTreeSet::new();
    for slot in body.iter() {
        let stmt = ctx.ast.get_node_in_sub_range(slot);
        let Some(source) = side_effect_source(stmt, ctx) else {
            continue;
        };
        let source = source.strip_suffix(".js").unwrap_or(source);
        if !entry {
            if let Some(id) = source.strip_prefix("core-js/modules/").and_then(module_id) {
                required.remove(&id);
            }
            continue;
        }
        let source = source.strip_suffix("/index").unwrap_or(source);
        if let Some(ids) = entry_modules(source) {
            let mut modules = options.select(ids.iter().copied());
            modules.retain(|id| !required.contains(id) && emitted.insert(*id));
            expanded.push((stmt, modules));
        }
    }
    if required.is_empty() && expanded.is_empty() {
        return;
    }
    let mut output = Vec::with_capacity(body.len() + required.len() + emitted.len());
    output.extend(
        required
            .into_iter()
            .map(|id| dependency(id, ctx.ast.is_module(), ctx)),
    );
    let mut replacements = expanded.into_iter().peekable();
    for slot in body.iter() {
        let stmt = ctx.ast.get_node_in_sub_range(slot);
        let Some((_, ids)) = replacements.next_if(|(original, _)| *original == stmt) else {
            output.push(stmt);
            continue;
        };
        let import = stmt.is_import_declaration(ctx.ast);
        for (index, id) in ids.into_iter().enumerate() {
            let dep = dependency(id, import, ctx);
            if index == 0 {
                ctx.inherits_comments(dep, stmt);
            }
            output.push(dep);
        }
    }
    let output = ctx.ast.add_sub_range(output);
    program.set_body(ctx.ast, output);
    ctx.index_allocations();
}

fn side_effect_source<'a>(stmt: Stmt, ctx: &TransformCtx<'_, 'a>) -> Option<&'a str> {
    let ast = &*ctx.ast;
    let source = if let Some(import) = stmt.as_import_declaration(ast) {
        if !import.specifiers(ast).is_empty()
            || !import.attributes(ast).is_empty()
            || import.phase(ast).is_some()
        {
            return None;
        }
        import.source(ast)
    } else {
        let call = stmt
            .as_expression_statement(ast)?
            .expression(ast)
            .as_call_expression(ast)?;
        let callee = call.callee(ast).as_identifier_reference(ast)?;
        let arguments = call.arguments(ast);
        if call.optional(ast)
            || arguments.len() != 1
            || ast.get_utf8(callee.name(ast)) != "require"
            || ctx.reference_symbol(callee.node_id()).is_some()
        {
            return None;
        }
        let arg = ast.get_node_in_sub_range(arguments.iter().next()?);
        let ArgumentData::Expr(value) = ast.argument_data(arg) else {
            return None;
        };
        value.as_string_literal(ast)?
    };
    ast.get_wtf8(source.value(ast)).as_str()
}

fn dependency(id: Id, import: bool, ctx: &mut TransformCtx<'_, '_>) -> Stmt {
    let name = tables::MODULES[usize::from(id)].0;
    let path = format!("core-js/modules/{name}.js");
    let value = ctx.ast.add_wtf8(path.as_str().into());
    let source = ctx
        .ast
        .string_literal(DUMMY_SP, value, ctx.ast.empty_utf8());
    if import {
        return Stmt::ImportDeclaration(ctx.ast.import_declaration(
            DUMMY_SP,
            SubRange::empty(),
            source,
            SubRange::empty(),
            None,
            ImportOrExportKind::Value,
        ));
    }
    let callee = ctx.host_global("require");
    let call = ctx.call(callee, [Argument::Expr(Expr::StringLiteral(source))]);
    ctx.ast.stmt_expression_statement(DUMMY_SP, call)
}
