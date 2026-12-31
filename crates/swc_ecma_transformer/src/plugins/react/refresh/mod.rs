//! `cargo run --example react_refresh`
//!
//! ```jsx
#![doc = include_str!("../../../../examples/react_refresh/input.jsx")]
//! ```

use super::{ReactRefreshOptions, RuntimeBindings};
use crate::{TransformInput, context::UidGenerator};
use signatures::SignatureTransformer;
use swc_next_ecma_ast::{Stmt, VisitMutWith};

mod build;
mod digest;
mod hooks;
mod registration;
mod signatures;

impl TransformInput<'_, '_> {
    pub(super) fn refresh(
        &mut self,
        options: &ReactRefreshOptions,
        bindings: &RuntimeBindings<'_>,
    ) -> Option<Stmt> {
        let program = self.ctx.root_program();
        // SAFETY: The pipeline supplies this AST's current model. Registration
        // and signature injection retain source handles and allocate new handles in this AST.
        let ast = unsafe { self.ctx.ast_mut() };
        let semantic = &self.semantic;
        let interner = &mut self.interner;
        let mut uid = UidGenerator::new();
        for &name in semantic.symbol_names() {
            uid.observe_wtf8(ast, interner, name);
        }
        for &name in semantic.reference_names() {
            uid.observe_utf8(ast, interner, name);
        }
        for name in bindings.implicit_roots().into_iter().flatten() {
            uid.observe_str(interner, name);
        }
        for callback in [&options.refresh_reg, &options.refresh_sig] {
            let root = callback
                .split_once('.')
                .map_or(callback.as_str(), |(root, _)| root);
            uid.observe_str(interner, root);
        }
        registration::transform(program, ast, semantic, options, interner, &mut uid);

        // Registration keeps source functions, references, and scopes intact.
        let mut signatures = SignatureTransformer::new(ast, semantic, options, interner, uid);
        program.visit_mut_children_with(&mut signatures);
        let runtime_import_anchor = signatures.program_signature_declaration();
        // Refresh runs before the shared visitor. Bind its generated names
        // before TypeScript and JSX resolve their runtime dependencies.
        self.analyze();
        runtime_import_anchor
    }
}
