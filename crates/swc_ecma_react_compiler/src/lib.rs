//! React Compiler transform and lint APIs for the SWC Next AST.

mod comments;
mod convert;
pub mod diagnostics;
mod options;
mod rename;
mod scope;

pub use options::*;
use react_compiler::entrypoint::{
    compile_result::{CompileResult, LoggerEvent},
    program::compile_program,
};
use swc_next_ecma_ast::{Ast, AstCtx, NodeKind, NodeKindData, VariableKind};

#[derive(Default)]
pub struct TransformResult {
    /// Whether a compiled body was installed in the input AST.
    pub changed: bool,
    pub diagnostics: Vec<diagnostics::DiagnosticMessage>,
    pub events: Vec<LoggerEvent>,
}

/// Compile a pre-parsed program in place. A skipped program keeps its root.
pub fn transform(
    ctx: &mut AstCtx,
    options: PluginOptions,
) -> Result<TransformResult, &'static str> {
    // SAFETY: Only inspect handles belonging to this context.
    let Some(check_using) = prefilter(unsafe { ctx.ast() }, &options) else {
        return Ok(TransformResult::default());
    };
    // The React compiler recursively lowers and drops owned expression trees.
    // Keep that work on a compiler stack, including in the Wasm guest.
    let stack = if cfg!(target_family = "wasm") {
        16 << 20
    } else {
        64 << 20
    };
    stacker::maybe_grow(stack, stack, || {
        if check_using && has_live_using(unsafe { ctx.ast() }) {
            return Ok(TransformResult::default());
        }
        compile(ctx, options)
    })
}

fn compile(ctx: &mut AstCtx, options: PluginOptions) -> Result<TransformResult, &'static str> {
    let model = swc_next_ecma_semantic::analyze(&*ctx, Default::default()).semantic;
    // SAFETY: Scope and node handles are all read from this model’s own AST.
    let scope = scope::scope_info(unsafe { model.ctx().ast() }, model.semantic());
    // SAFETY: Conversion only appends nodes and publishes handles from this AST.
    let ast = unsafe { ctx.ast_mut() };
    let mut bridge = convert::Context::new(ast);
    let file = bridge.file()?;
    let no_emit = options.no_emit;
    let result = compile_program(file, scope.clone(), options);
    let diagnostics = diagnostics::compile_result_to_diagnostics(&result, no_emit);
    let mut changed = false;
    let events = match result {
        CompileResult::Success {
            ast,
            events,
            renames,
            ..
        } => {
            if !no_emit && let Some(file) = ast {
                bridge.replace(&file)?;
                changed = true;
                rename::apply_renames(ctx, &scope, &renames);
                comments::preserve_anchors(ctx);
            }
            events
        }
        CompileResult::Error { events, .. } => events,
    };
    Ok(TransformResult {
        changed,
        diagnostics,
        events,
    })
}

// None: no possible candidate. Some(true): verify that any `using` is live.
fn prefilter(ast: &Ast, options: &PluginOptions) -> Option<bool> {
    let mut candidate = !matches!(options.compilation_mode.as_str(), "infer" | "annotation");
    let mut maybe_using = false;
    for (id, &kind) in ast.node_kinds().iter_enumerated() {
        match kind {
            NodeKind::JsxElement | NodeKind::JsxFragment => candidate = true,
            NodeKind::VariableDeclaration => {
                if let NodeKindData::VariableDeclaration(d) = ast.kind_data(id)
                    && matches!(d.kind(ast), VariableKind::Using | VariableKind::AwaitUsing)
                {
                    maybe_using = true;
                }
            }
            NodeKind::Directive if !candidate => {
                if let NodeKindData::Directive(d) = ast.kind_data(id) {
                    let s = ast.get_utf8(d.value(ast));
                    candidate =
                        matches!(s, "use memo" | "use forget") || s.starts_with("use memo if(")
                }
            }
            NodeKind::IdentifierReference | NodeKind::IdentifierName if !candidate => {
                let name = match ast.kind_data(id) {
                    NodeKindData::IdentifierReference(n) => n.name(ast),
                    NodeKindData::IdentifierName(n) => n.name(ast),
                    _ => unreachable!(),
                };
                candidate = react_compiler_hir::environment::is_hook_name(ast.get_utf8(name));
            }
            _ => {}
        }
    }
    candidate.then_some(maybe_using)
}

// Earlier plugins may have replaced a `using` declaration, leaving its old
// node in the arena. Only a declaration reachable from the root is a bailout.
fn has_live_using(ast: &Ast) -> bool {
    use swc_next_ecma_ast::{VariableDeclaration, Visit, VisitWith};
    struct Using<'s, 'a> {
        ast: &'s Ast<'a>,
        found: bool,
    }
    impl<'a> Visit<'a> for Using<'_, 'a> {
        const VISIT_TS_TYPES: bool = false;
        fn ast(&self) -> &Ast<'a> {
            self.ast
        }
        fn visit_variable_declaration(&mut self, v: VariableDeclaration) {
            if matches!(
                v.kind(self.ast),
                VariableKind::Using | VariableKind::AwaitUsing
            ) {
                self.found = true
            } else if !self.found {
                v.visit_children_with(self)
            }
        }
    }
    let mut visitor = Using { ast, found: false };
    ast.root_program().visit_with(&mut visitor);
    visitor.found
}

/// Collect lint diagnostics without changing the program.
pub fn lint(
    ctx: &mut AstCtx,
    mut options: PluginOptions,
) -> Result<Vec<diagnostics::DiagnosticMessage>, &'static str> {
    options.no_emit = true;
    Ok(transform(ctx, options)?.diagnostics)
}

#[cfg(test)]
mod tests;
