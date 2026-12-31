//! Module conversion sees the finalized runtime interface. It reads the
//! binding identities from lowering, then replaces the enclosing scope.

mod amd;
mod build;
mod commonjs;
mod factory;
mod jsx;
mod record;
mod rewrite;
mod systemjs;
mod umd;

use swc_next_ecma_ast::{SourceType, SymbolId, TraverseMutCtx, TraverseMutWith};

use crate::{
    TransformerOptions,
    context::{TransformCtx, TransformerState},
};
use record::Module;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ModuleOptions {
    pub format: ModuleFormat,
    pub interop: ImportInterop,
    pub preserve_dynamic_import: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ModuleFormat {
    #[default]
    Preserve,
    CommonJs,
    Amd,
    Umd,
    SystemJs,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ImportInterop {
    /// Respect a dependency's __esModule marker.
    #[default]
    Babel,
    /// The default export is the dependency's module.exports.
    Node,
    /// Use the dependency's own properties without conversion.
    None,
}

#[cfg(feature = "checks")]
pub(crate) fn checks(checks: &mut crate::checks::Checks<'_>) {
    use swc_next_ecma_ast::NodeKind;

    if checks.options.module.format != ModuleFormat::Preserve {
        checks.absent(
            "Module",
            &[
                NodeKind::ImportDeclaration,
                NodeKind::ExportNamedDeclaration,
                NodeKind::ExportDefaultDeclaration,
                NodeKind::ExportAllDeclaration,
            ],
        );
    }
}

type Context<'c, 'a> = TraverseMutCtx<'c, 'a, TransformerState<'a>>;

pub(crate) fn convert<'a>(
    options: &TransformerOptions,
    jsx_imports: &[SymbolId],
    ctx: &mut Context<'_, 'a>,
) -> bool {
    let format = options.module.format;
    if format == ModuleFormat::Preserve || !ctx.ast.is_module() {
        return false;
    }
    if let Some(span) = ctx.state.module_await
        && format != ModuleFormat::SystemJs
    {
        TransformCtx::new(ctx).report(swc_next_ecma_ast::Diagnostic::error(
            "Top-level await requires preserved modules or SystemJS output",
            span,
        ));
        return false;
    }
    let program = ctx.ast.root_program();
    let start = factory::start(program, ctx.ast);
    let mut module = Module::collect(options, program, jsx_imports, &mut TransformCtx::new(ctx));
    if format == ModuleFormat::SystemJs {
        module.system = Some(Box::new(systemjs::System::new(
            &module,
            options,
            ctx.state.module_await.is_some(),
            &mut TransformCtx::new(ctx),
        )));
    }
    let _ = program.traverse_mut_with(&mut module, ctx);
    let mut ctx = TransformCtx::new(ctx);
    let kind = match format {
        ModuleFormat::CommonJs => {
            commonjs::emit(module, program, &mut ctx);
            SourceType::CommonJs
        }
        ModuleFormat::Amd | ModuleFormat::Umd => {
            let factory = factory::Factory::new(&module, program, &mut ctx);
            let call = if format == ModuleFormat::Amd {
                amd::emit(factory, start, &mut ctx)
            } else {
                umd::emit(factory, options.filename.as_deref(), &mut ctx)
            };
            factory::wrap(program, start, call, &mut ctx);
            SourceType::Script
        }
        ModuleFormat::SystemJs => {
            let system = module.system.take().expect("System.register context");
            if system.needs_helpers(&module) {
                module.ensure_helpers(&mut ctx);
            }
            let call = system.emit(&module, program, &mut ctx);
            factory::wrap(program, start, call, &mut ctx);
            SourceType::Script
        }
        ModuleFormat::Preserve => unreachable!(),
    };
    ctx.ast.set_source_metadata(kind, ctx.ast.lang());
    ctx.index_allocations();
    true
}
