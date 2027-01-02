//! `cargo run --example export_namespace_from`
//!
//! ```js
#![doc = include_str!("../../examples/export_namespace_from/input.js")]
//! ```

use swc_next_ecma_ast::{
    DUMMY_SP, ExportAllDeclaration, GetSpan, ImportDeclarationSpecifier, ImportOrExportKind, Stmt,
    SubRange,
};
use swc_next_ecma_semantic::SymbolFlags;

use crate::context::{Anchor, BoundIdentifier, TransformCtx};

#[cfg(feature = "checks")]
crate::checks::feature_checks! {
    ExportNamespaceFrom => ExportAllDeclaration(ast, export) {
        export.export_kind(ast) == ImportOrExportKind::Value && export.exported(ast).is_some()
    }
}

pub(crate) fn lower(node: ExportAllDeclaration, ctx: &mut TransformCtx<'_, '_>) -> Option<Stmt> {
    if node.export_kind(ctx.ast) != ImportOrExportKind::Value {
        return None;
    }
    let exported = node.exported(ctx.ast)?;
    // String export names need not be valid binding identifiers.
    let base = exported
        .as_identifier_name(ctx.ast)
        .map(|id| format!("_{}", ctx.ast.get_utf8(id.name(ctx.ast))));
    let binding = BoundIdentifier::named(
        ctx,
        ctx.program_scope(),
        base.as_deref().unwrap_or("_namespace"),
        SymbolFlags::IMPORT,
    );
    let import = ctx.add_node(|ast| {
        let specifier = ast.import_namespace_specifier(DUMMY_SP, binding.identifier);
        let specifiers = ast.add_sub_range([ImportDeclarationSpecifier::ImportNamespaceSpecifier(
            specifier,
        )]);
        ast.stmt_import_declaration(
            node.span(ast),
            specifiers,
            node.source(ast),
            node.attributes(ast),
            None,
            ImportOrExportKind::Value,
        )
    });
    let specifier = ctx.export_specifier(binding.identifier, exported);
    let export = ctx.add_node(|ast| {
        let specifiers = ast.add_sub_range([specifier]);
        ast.stmt_export_named_declaration(
            DUMMY_SP,
            None,
            specifiers,
            None,
            SubRange::empty(),
            ImportOrExportKind::Value,
        )
    });
    ctx.inject_statement(
        ctx.ast.root_program().node_id(),
        export,
        Anchor::After(import),
    );
    Some(import)
}
