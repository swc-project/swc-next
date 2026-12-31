//! Build the call before visiting its arguments so the driver can lower
//! JSX children and expressions in props in the same traversal.
//!
//! `cargo run --example jsx`
//!
//! ```jsx
#![doc = include_str!("../../../../examples/jsx/input.jsx")]
//! ```

use self::source::SourceLocations;
use super::JsxOptions;
use crate::context::{BoundIdentifier, TransformCtx};
pub(crate) use runtime::RuntimeBindings;
use swc_next_ecma_ast::{Lang, Program, Stmt};

mod build;
mod elements;
mod runtime;
mod source;
mod text;

#[derive(Clone, Copy)]
struct LoweringContext {
    opening_end: u32,
    automatic_fallback: bool,
}

pub(super) struct Jsx<'o> {
    options: &'o JsxOptions,
    pure: bool,
    bindings: RuntimeBindings<'o>,
    can_add_self: bool,
    source_locations: SourceLocations,
    source_path: &'o str,
    filename: Option<BoundIdentifier>,
    runtime_import_anchor: Option<Stmt>,
}

impl<'o> Jsx<'o> {
    pub(super) fn new(
        options: &'o JsxOptions,
        bindings: RuntimeBindings<'o>,
        pure: bool,
        source_path: Option<&'o str>,
        runtime_import_anchor: Option<Stmt>,
    ) -> Self {
        Self {
            options,
            pure,
            bindings,
            can_add_self: false,
            source_locations: SourceLocations::default(),
            source_path: source_path.unwrap_or_default(),
            filename: None,
            runtime_import_anchor,
        }
    }

    pub(super) fn finish_program(&mut self, program: Program, ctx: &mut TransformCtx<'_, '_>) {
        self.insert_program_bindings(program, ctx);
        let lang = match ctx.ast.lang() {
            Lang::Jsx => Lang::Js,
            Lang::Tsx => Lang::Ts,
            lang => lang,
        };
        ctx.ast.set_source_metadata(ctx.ast.source_type(), lang);
        ctx.index_allocations();
    }
}
