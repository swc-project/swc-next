//! File-wide decisions are made against the input bindings. All mutations
//! borrow the same context as the JavaScript and React hooks.
use super::analysis::TypeScriptAnalysis;
use crate::{
    TransformInput,
    context::{TransformCtx, TransformerState},
};
use rustc_hash::{FxHashMap, FxHashSet};
use swc_next_ecma_ast::{Ast, Lang, NodeId, SubRange, SymbolId, TraverseMutCtx};

mod bindings;
mod enums;
mod erase;
mod modules;
mod names;
mod namespaces;
mod parameters;
mod runtime;
mod statements;
mod visit;

use namespaces::NamespaceState;
use statements::StatementExpansion;

pub(crate) struct TypeScript<'ast> {
    verbatim_module_syntax: bool,
    declaration_file: bool,
    restore_esm: bool,
    commonjs_assignment: bool,
    legacy_decorators: bool,
    defer_imports: bool,
    pub(crate) metadata_enums: Option<FxHashMap<SymbolId, &'static str>>,
    analysis: TypeScriptAnalysis<'ast>,
    semantic_node_count: usize,
    runtime_binding_scopes: Vec<FxHashSet<SymbolId>>,
    namespaces: NamespaceState,
    source_name_owners: Option<FxHashMap<&'ast [u8], SymbolId>>,
}

impl<'ast> TypeScript<'ast> {
    #[inline]
    fn is_generated(&self, node: NodeId) -> bool {
        node.index() >= self.semantic_node_count
    }

    /// Generated reads need bindings. Both reads and assignment targets can
    /// need qualification inside an enum or namespace wrapper.
    #[inline]
    pub(crate) fn needs_reference(&self, node: NodeId) -> bool {
        self.is_generated(node) || self.namespaces.is_active()
    }

    #[inline]
    pub(crate) fn inlines_member(&self, node: NodeId) -> bool {
        self.analysis.inline_const_enum_use(node).is_some()
    }

    pub(crate) fn new(
        settings: &super::TypeScriptOptions,
        syntax: super::Syntax,
        input: &mut TransformInput<'_, 'ast>,
        dependencies: FxHashSet<SymbolId>,
        decorators: Option<crate::DecoratorOptions>,
        defines: bool,
    ) -> Self {
        let program = input.ctx.root_program();
        // SAFETY: The program belongs to the exclusive input and analysis only
        // reads the source tree. Declaration files have no runtime content.
        let ast = unsafe { input.ctx.ast_mut() };
        let declaration_file = ast.lang() == Lang::Dts;
        let analysis = if declaration_file {
            program.set_directives(ast, SubRange::empty());
            program.set_body(ast, SubRange::empty());
            program.set_hashbang(ast, None);
            ast.clear_attached_comments();
            TypeScriptAnalysis::default()
        } else {
            TypeScriptAnalysis::analyze(
                program,
                ast,
                &input.semantic,
                settings,
                syntax,
                dependencies,
            )
        };
        Self {
            verbatim_module_syntax: settings.verbatim_module_syntax,
            declaration_file,
            restore_esm: false,
            commonjs_assignment: false,
            metadata_enums: decorators
                .filter(|d| d.metadata)
                .map(|_| Default::default()),
            legacy_decorators: decorators
                .is_some_and(|d| d.version == crate::DecoratorVersion::Legacy),
            defer_imports: (defines || decorators.is_some_and(|d| d.metadata))
                && !settings.verbatim_module_syntax,
            analysis,
            semantic_node_count: ast.node_count(),
            runtime_binding_scopes: Vec::new(),
            namespaces: NamespaceState::default(),
            source_name_owners: None,
        }
    }

    pub(crate) fn with<'v>(
        &'v mut self,
        ctx: &'v mut TraverseMutCtx<'_, 'ast, TransformerState<'ast>>,
    ) -> TypeScriptLowerer<'v, 'ast> {
        TypeScriptLowerer {
            state: self,
            ctx: TransformCtx::new(ctx),
        }
    }
}

pub(crate) struct TypeScriptLowerer<'visit, 'ast> {
    state: &'visit mut TypeScript<'ast>,
    ctx: TransformCtx<'visit, 'ast>,
}

impl<'ast> TypeScriptLowerer<'_, 'ast> {
    fn ast(&mut self) -> &mut Ast<'ast> {
        self.ctx.ast
    }

    fn ast_ref(&self) -> &Ast<'ast> {
        self.ctx.ast
    }
}
