//! `cargo run --example amd`
//!
//! ```js
#![doc = include_str!("../../examples/amd/input.js")]
//! ```

use swc_next_ecma_ast::{Ast, CommentKind, Expr};

use super::factory::Factory;
use crate::context::TransformCtx;

pub(super) fn emit(factory: Factory, start: u32, ctx: &mut TransformCtx<'_, '_>) -> Expr {
    let mut args = Vec::new();
    if let Some(id) = module_id(ctx.ast, start) {
        args.push(ctx.string(id));
    }
    args.push(factory.dependencies(ctx));
    args.push(factory.function);
    let define = ctx.ident("define");
    ctx.invoke(define, args)
}

fn module_id<'a>(ast: &Ast<'a>, start: u32) -> Option<&'a str> {
    ast.comments()
        .iter()
        .rev()
        .filter(|comment| comment.kind == CommentKind::Line && comment.span.end <= start)
        .find_map(|comment| {
            let comment = ast.get_utf8(comment.value(ast.source().as_bytes()));
            let tag = comment.strip_prefix('/')?.trim();
            let end = tag.strip_suffix("/>")?;
            let (name, attrs) = end.split_once(char::is_whitespace)?;
            if !name.eq_ignore_ascii_case("<amd-module") {
                return None;
            }
            let (attr, value) = attrs.split_once('=')?;
            if !attr.trim().eq_ignore_ascii_case("name") {
                return None;
            }
            let value = value.trim_start();
            let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            value[1..].split_once(quote).map(|(name, _)| name)
        })
}
