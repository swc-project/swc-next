use super::{module_ref_rewriter::rewrite_import_bindings, syntax_strip, util::ModuleCtx};

mod emit;

/// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_module/src/umd.rs#L36>.
/// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_module/src/umd.rs#L77>.
pub(super) fn umd(cx: &mut ModuleCtx<'_, '_>, filename: Option<&str>) {
    let mut module = syntax_strip::lower(cx);
    rewrite_import_bindings(&mut module.body, cx, &module.import_map);
    emit::emit(cx, module, filename.unwrap_or("input.js"));
}
