use swc_next_ecma_ast::*;

use crate::common::TraverseCtx;

use super::{ImportInterop, ModuleOptions, ModuleType, module_record::SourceModule};

/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_transforms_module/src/import_analysis.rs#L12>.
/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_transforms_module/src/import_analysis.rs#L41>.
pub(super) fn import_analyzer(
    ast: &mut Ast<'_>,
    ctx: &mut TraverseCtx<'_>,
    options: ModuleOptions,
) {
    let source = SourceModule::collect(ast, ctx.resolver);
    let mut has_wildcard = false;
    for request in source.requested_modules.values() {
        if request.usage.has_star_export() {
            ctx.helpers.enable(ctx.resolver, "export_star");
        }
    }

    if options.import_interop == ImportInterop::None {
        return;
    }

    for request in source.requested_modules.values() {
        if options.import_interop == ImportInterop::Swc
            && request.usage.needs_interop()
            && !request.usage.has_named()
        {
            ctx.helpers.enable(ctx.resolver, "interop_require_default");
        }
        if request.usage.needs_namespace_object() {
            has_wildcard = true;
        }
    }

    if has_wildcard {
        ctx.helpers.enable(ctx.resolver, "interop_require_wildcard");
    } else if !options.ignore_dynamic
        && matches!(options.r#type, ModuleType::CommonJs | ModuleType::Amd)
    {
        let mut visitor = ImportAnalyzer {
            ast,
            dynamic_import_found: false,
        };
        visitor.ast.root_program().visit_with(&mut visitor);
        if visitor.dynamic_import_found {
            ctx.helpers.enable(ctx.resolver, "interop_require_wildcard");
        }
    }
}

/// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_transforms_module/src/import_analysis.rs#L21>.
struct ImportAnalyzer<'a, 'ast> {
    ast: &'a Ast<'ast>,
    dynamic_import_found: bool,
}

impl<'ast> Visit<'ast> for ImportAnalyzer<'_, 'ast> {
    const VISIT_TS_TYPES: bool = false;
    fn ast(&self) -> &Ast<'ast> {
        self.ast
    }

    /// SWC: <https://github.com/swc-project/swc/blob/3ad7952d41f6ee568ce1e7084a44e2b6aafa3752/crates/swc_ecma_transforms_module/src/import_analysis.rs#L112>.
    fn visit_import_expression(&mut self, import: ImportExpression) {
        if import.phase(self.ast).is_none() && !import.sync(self.ast) {
            self.dynamic_import_found = true;
        } else if !self.dynamic_import_found {
            import.visit_children_with(self);
        }
    }
}
