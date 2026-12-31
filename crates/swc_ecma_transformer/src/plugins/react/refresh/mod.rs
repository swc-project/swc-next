//! `cargo run --example react_refresh`
//!
//! ```jsx
#![doc = include_str!("../../../../examples/react_refresh/input.jsx")]
//! ```

use super::{ReactRefreshOptions, RuntimeBindings};
use crate::{TransformInput, context::UidGenerator};
use signatures::SignatureTransformer;
use swc_next_ecma_ast::{Stmt, VisitMutWith};

mod analysis;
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
        let mut uid = UidGenerator::from_source(
            ast,
            interner,
            semantic.symbol_names(),
            semantic.iter_declarations(),
            semantic.reference_names(),
        );
        for name in bindings.implicit_roots().into_iter().flatten() {
            uid.observe_str(interner, name);
        }
        for callback in [&options.refresh_reg, &options.refresh_sig] {
            let root = callback
                .split_once('.')
                .map_or(callback.as_str(), |(root, _)| root);
            uid.observe_str(interner, root);
        }
        let analysis = analysis::Analysis::collect(program, ast, semantic);
        let original_nodes = ast.node_count();
        registration::transform(
            program,
            ast,
            semantic,
            options,
            interner,
            &mut uid,
            analysis.used_in_jsx,
        );

        // Registration wraps expressions but retains each function's identity.
        let runtime_import_anchor = if analysis.signatures.is_empty() {
            None
        } else {
            let mut signatures =
                SignatureTransformer::new(ast, analysis.signatures, options, interner, &mut uid);
            program.visit_mut_children_with(&mut signatures);
            signatures.program_signature_declaration()
        };
        // The driver can reuse the source names and every reservation made here.
        self.used_names = Some(uid);
        // Both transforms only change bindings by inserting nodes. Bind new
        // names before TypeScript and JSX resolve their runtime dependencies.
        if ast.node_count() != original_nodes {
            self.analyze();
        }
        runtime_import_anchor
    }
}
