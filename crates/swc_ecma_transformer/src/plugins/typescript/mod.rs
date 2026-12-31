//! `cargo run --example typescript`
//!
//! ```ts
#![doc = include_str!("../../../examples/typescript/input.ts")]
//! ```

use swc_next_ecma_ast::{Lang, SubRange};

use crate::MultiPassTransformer;

mod analysis;
mod lower;

mod options;
pub use options::{JsxImportOptions, TypeScriptOptions};

impl MultiPassTransformer<'_, '_> {
    // The caller must reanalyze before the next pass or discard the pipeline.
    pub(crate) fn typescript(&mut self, options: &TypeScriptOptions, jsx_automatic: bool) {
        let program = self.ctx.root_program();
        // SAFETY: The pipeline supplies this AST's current model. Lowering
        // uses only handles from this AST and preserves its invariants.
        let ast = unsafe { self.ctx.ast_mut() };
        let semantic = &self.semantic;
        let interner = &mut self.interner;
        if ast.lang() == Lang::Dts {
            program.set_directives(ast, SubRange::empty());
            program.set_body(ast, SubRange::empty());
            program.set_hashbang(ast, None);
            ast.clear_attached_comments();
            return;
        }

        let dependencies =
            analysis::jsx_dependencies(program, ast, semantic, &options.jsx, jsx_automatic);
        let analysis =
            analysis::TypeScriptAnalysis::analyze(program, ast, semantic, options, dependencies);
        lower::TypeScriptLowerer::new(options, jsx_automatic, analysis, ast, semantic, interner)
            .lower_program(program);
        let lang = if ast.is_jsx() { Lang::Jsx } else { Lang::Js };
        ast.set_source_metadata(ast.source_type(), lang);
    }
}
