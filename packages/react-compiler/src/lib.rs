#![cfg(target_arch = "wasm32")]

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::AstCtx;
use swc_next_ecma_react_compiler::{default_plugin_options, transform};

swc_next_ecma_ast::wasm_plugin!(compile);

fn compile<'a>(_: &'a Allocator, ctx: &mut AstCtx<'a>) {
    // The guest ABI has no diagnostic channel. A conversion error leaves the
    // program unchanged; Rust callers can inspect the result of `transform`.
    let _ = transform(ctx, default_plugin_options());
}
