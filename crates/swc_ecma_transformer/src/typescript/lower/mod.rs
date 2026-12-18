use super::{TypeScriptOptions, analysis::TypeScriptAnalysis};
use crate::{
    context::CommentState,
    intern::{StringId, StringInterner},
    uid::UidGenerator,
};
use rustc_hash::{FxHashMap, FxHashSet};
use swc_next_allocator::IndexVec;
use swc_next_ecma_ast::{Ast, Program, SourceType, SymbolId, VisitMut};
use swc_next_ecma_semantic::Semantic;

mod bindings;
mod enums;
mod erase;
mod lexical_env;
mod modules;
mod names;
mod namespaces;
mod parameters;
mod runtime;
mod statements;
mod visit;

use names::SourceNameOwner;
use namespaces::NamespaceState;
use statements::StatementExpansion;

pub(super) struct TypeScriptLowerer<'visit, 'ast> {
    ast: &'visit mut Ast<'ast>,
    options: &'visit TypeScriptOptions,
    jsx_automatic: bool,
    analysis: TypeScriptAnalysis<'ast>,
    semantic: &'visit Semantic<'ast>,
    interner: &'visit mut StringInterner<'ast>,
    semantic_node_count: usize,
    comments: CommentState,
    runtime_binding_scopes: Vec<FxHashSet<SymbolId>>,
    enum_member_symbols: FxHashMap<SymbolId, FxHashSet<SymbolId>>,
    namespaces: NamespaceState,
    // Lazy dense index keyed by StringId.
    source_name_owners: Option<IndexVec<StringId, SourceNameOwner>>,
    uid_generator: Option<UidGenerator>,
}

impl<'visit, 'ast> TypeScriptLowerer<'visit, 'ast> {
    pub(super) fn new(
        options: &'visit TypeScriptOptions,
        jsx_automatic: bool,
        analysis: TypeScriptAnalysis<'ast>,
        ast: &'visit mut Ast<'ast>,
        semantic: &'visit Semantic<'ast>,
        interner: &'visit mut StringInterner<'ast>,
    ) -> Self {
        let semantic_node_count = ast.node_count();
        Self {
            ast,
            options,
            jsx_automatic,
            analysis,
            semantic,
            interner,
            semantic_node_count,
            comments: CommentState::default(),
            runtime_binding_scopes: Vec::new(),
            enum_member_symbols: FxHashMap::default(),
            namespaces: NamespaceState::default(),
            source_name_owners: None,
            uid_generator: None,
        }
    }

    pub(super) fn lower_program(mut self, program: Program) {
        let body = program.body(self.ast());
        if let Some(body) = self.lower_statement_list(body) {
            program.set_body(self.ast(), body);
        }
        if self.ast_ref().source_type() == SourceType::Module
            && !self.has_module_indicator(program.body(self.ast_ref()))
        {
            self.append_esm_marker(program);
        }

        self.comments.flush(self.ast);
    }

    pub(super) fn ast_ref(&self) -> &Ast<'ast> {
        self.ast
    }
}
