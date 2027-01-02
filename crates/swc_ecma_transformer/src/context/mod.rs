//! Shared state for one program. Plug-ins register generated bindings and
//! references as they build nodes. The driver attaches queued statements
//! and class members when it leaves their containers.

use crate::{Feature, features::ActiveFeatures};
use swc_next_ecma_ast::{
    Ast, Diagnostic, GetSpan, NodeId, NodeKindData, ScopeId, Span, Stmt, TraverseMutCtx,
};

mod bindings;
mod comments;
mod container;
mod expression;
mod function;
mod global_constant;
mod helpers;
mod lexical_env;
pub(crate) use lexical_env::visit_class_outer_expressions;
mod semantic;
mod statement_injector;
mod uid;

pub(crate) use comments::CommentState;
pub(crate) use container::{Container, ContainerOwner, ContainerOwnerChild};
pub(crate) use expression::AssignmentOrder;
pub(crate) use global_constant::GlobalConstant;
pub(crate) use semantic::BoundIdentifier;
pub(crate) use statement_injector::{Anchor, StatementInjector};

pub(crate) use helpers::HelperKind;
use helpers::Helpers;
use swc_next_ecma_semantic::{ScopeModel, Semantic, SymbolFlags, TypeScriptBindings};
pub(crate) use uid::{UidGenerator, write_u64_decimal};

/// Configuration, caches and pending work for a single transform.
/// Plug-ins access state through the context's mutation APIs.
pub(crate) struct TransformerState<'a> {
    pub(crate) features: ActiveFeatures,
    /// Module conversion can request the first UID after type erasure has
    /// already changed the AST language to JavaScript.
    source_is_ts: bool,
    pub(crate) path: Vec<NodeId>,
    pub(crate) convert_modules: bool,
    pub(crate) module_await: Option<Span>,
    pub(crate) diagnostics: Vec<Diagnostic>,
    scope: ScopeFrame,
    scope_stack: Vec<ScopeFrame>,
    adopted_scopes: rustc_hash::FxHashMap<ScopeId, ScopeId>,
    pub(crate) semantic: ScopeModel<'a>,
    typescript: TypeScriptBindings<'a>,
    pub(crate) helpers: Helpers,
    pub(crate) statement_injector: StatementInjector,
    pub(crate) container: Container,
    pub(crate) comments: CommentState,
    pub(crate) used_names: Option<UidGenerator<'a>>,
}

#[derive(Clone, Copy)]
struct ScopeFrame {
    depth: usize,
    id: ScopeId,
    /// Direct children moved here still refer to their original scope.
    adopt_from: Option<ScopeId>,
}

impl<'a> TransformerState<'a> {
    /// References among the new owner's direct children still need to move.
    #[inline]
    pub(crate) fn is_adopting(&self) -> bool {
        self.scope.adopt_from.is_some()
    }

    #[inline]
    pub(crate) fn enter_scope(&mut self, node: NodeId, scope: Option<ScopeId>) {
        if let Some(source) = self.scope.adopt_from {
            self.adopt_scope_entry(node, scope, source);
        }
        if let Some(scope) = scope {
            self.push_scope(scope);
        }
    }

    // Claim pending moves only when traversal reaches the new owner. A
    // nested scope suspends its parent's moves until we return to it.
    #[inline(never)]
    pub(crate) fn push_scope(&mut self, id: ScopeId) {
        self.scope_stack.push(self.scope);
        self.scope = ScopeFrame {
            id,
            depth: self.path.len(),
            adopt_from: self.adopted_scopes.remove(&id),
        };
    }

    #[cold]
    fn adopt_scope_entry(&mut self, node: NodeId, scope: Option<ScopeId>, source: ScopeId) {
        if let Some(child) = scope {
            if self.semantic.scope(child).parent == Some(source) {
                self.semantic.reparent_scope(child, self.scope.id);
            }
        } else if let Some(id) = self.semantic.reference_of(node)
            && self.semantic.reference(id).scope == source
        {
            self.semantic
                .move_reference_to_scope(id, source, self.scope.id);
        }
    }

    #[inline]
    pub(crate) fn exit_scope(&mut self) {
        if self.scope.depth == self.path.len() {
            self.scope = self.scope_stack.pop().expect("balanced scope traversal");
        }
    }

    pub(crate) fn new(
        semantic: Semantic<'a>,
        used_names: Option<UidGenerator<'a>>,
        features: ActiveFeatures,
        source_is_ts: bool,
    ) -> Self {
        let (semantic, typescript) = ScopeModel::with_typescript(semantic);
        Self {
            features,
            source_is_ts,
            typescript,
            path: Vec::with_capacity(64),
            convert_modules: false,
            module_await: None,
            diagnostics: Vec::new(),
            scope: ScopeFrame {
                id: ScopeId::ROOT,
                depth: 0,
                adopt_from: None,
            },
            scope_stack: Vec::with_capacity(64),
            adopted_scopes: Default::default(),
            semantic,
            helpers: Helpers::default(),
            statement_injector: Default::default(),
            container: Default::default(),
            comments: Default::default(),
            used_names,
        }
    }
}

/// Borrowed context for AST reads and synchronized transform operations.
pub struct TransformCtx<'c, 'a> {
    pub ast: &'c mut Ast<'a>,
    state: &'c mut TransformerState<'a>,
}

impl<'c, 'a> TransformCtx<'c, 'a> {
    #[inline]
    pub(crate) fn active(&self, feature: Feature) -> bool {
        self.state.features.contains(feature)
    }

    /// Make newly emitted syntax visible to later hooks in the same walk.
    #[inline]
    pub(crate) fn activate(&mut self, feature: Feature) {
        self.state.features.activate(feature);
    }

    pub(crate) fn new(ctx: &'c mut TraverseMutCtx<'_, 'a, TransformerState<'a>>) -> Self {
        Self {
            ast: ctx.ast,
            state: &mut ctx.state,
        }
    }

    pub(crate) fn converts_modules(&self) -> bool {
        self.state.convert_modules
    }

    /// Register the first suspension while its source span is still available.
    /// Lowering for-await later creates awaits in the loop and its finalizer.
    pub(crate) fn observe_await(&mut self, node: impl GetSpan) {
        if self.converts_modules() && self.state.module_await.is_none() && self.in_module_scope() {
            self.state.module_await = Some(node.span(self.ast));
        }
    }

    pub(crate) fn in_module_scope(&self) -> bool {
        !self.ancestors().skip(1).any(|node| {
            matches!(
                self.ast.kind_data(node),
                NodeKindData::Function(_)
                    | NodeKindData::ArrowFunctionExpression(_)
                    | NodeKindData::StaticBlock(_)
            )
        })
    }

    pub(crate) fn report(&mut self, diagnostic: Diagnostic) {
        self.state.diagnostics.push(diagnostic);
    }

    pub(crate) fn index_allocations(&mut self) {
        self.state.semantic.grow_to(self.ast.node_count());
    }

    pub fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    /// The new owner will be visited by the driver. Reparent its incoming
    /// references and child scopes at that point, avoiding a separate walk
    /// through each moved initializer (including any nested classes).
    pub(crate) fn adopt_unvisited_children(&mut self, source: ScopeId, target: ScopeId) {
        self.state.adopted_scopes.insert(target, source);
    }

    pub(crate) fn current_scope(&self) -> ScopeId {
        self.state.scope.id
    }

    /// Owner of the current lexical environment and the child we entered from it.
    pub(crate) fn scope_path(&self) -> &[NodeId] {
        let start = self.state.scope.depth.saturating_sub(1);
        &self.state.path[start..]
    }

    pub fn semantic(&self) -> &ScopeModel<'a> {
        &self.state.semantic
    }

    pub(crate) fn typescript(&self) -> &TypeScriptBindings<'a> {
        &self.state.typescript
    }

    pub(crate) fn typed_ast(&mut self) -> (&mut Ast<'a>, &ScopeModel<'a>, &TypeScriptBindings<'a>) {
        (self.ast, &self.state.semantic, &self.state.typescript)
    }

    pub(crate) fn inherit_span(&mut self, child: impl GetSpan, span: swc_next_ecma_ast::Span) {
        self.state.comments.inherit(child.span(self.ast), span);
    }

    pub(crate) fn parent(&self) -> Option<NodeId> {
        self.state.path.iter().rev().nth(1).copied()
    }

    pub(crate) fn ancestors(&self) -> impl DoubleEndedIterator<Item = NodeId> + '_ {
        self.state.path.iter().rev().copied()
    }

    pub(crate) fn program_scope(&self) -> ScopeId {
        self.semantic()
            .scope_of(self.ast.root_program().node_id())
            .expect("program scope exists")
    }

    pub(crate) fn finish(&mut self) {
        self.state.comments.flush(self.ast);
        debug_assert!(self.state.path.is_empty());
        debug_assert!(self.state.scope_stack.is_empty());
        debug_assert!(self.state.adopted_scopes.is_empty());
        debug_assert!(self.state.statement_injector.is_empty());
        debug_assert!(self.state.helpers.is_empty());
        debug_assert!(self.state.container.is_empty());
    }
}

impl TransformCtx<'_, '_> {
    /// Redirect comments anchored at the replaced parent's start to the
    /// child's start. Existing child and interior anchors stay in place.
    pub fn inherits_comments<C: GetSpan, P: GetSpan>(&mut self, child: C, parent: P) -> C {
        if !self.ast.comments().is_empty() {
            self.state
                .comments
                .inherit(child.span(self.ast), parent.span(self.ast));
        }
        child
    }

    /// Append a member to the pending class body. The driver attaches the final list.
    pub fn push_container(&mut self, owner: ContainerOwnerChild) {
        match owner {
            ContainerOwnerChild::ClassBody((class_body, class_element)) => self
                .container_class_body_mut(class_body)
                .push(class_element),
        }
    }

    /// Prepend a prepared member, visible immediately through container_class_body.
    /// The caller must register new scope owners and references before insertion.
    #[expect(dead_code, reason = "Retain generic container insertion support")]
    pub fn unshift_container(&mut self, owner: ContainerOwnerChild) {
        match owner {
            ContainerOwnerChild::ClassBody((class_body, class_element)) => self
                .container_class_body_mut(class_body)
                .insert(0, class_element),
        }
    }

    /// Register a fresh var binding in the hoist target and queue its declaration.
    /// `base` is the complete identifier stem, including any leading underscore.
    pub fn generate_var(&mut self, scope: ScopeId, base: &str) -> BoundIdentifier {
        let scope = self.semantic().scope_hoist_target(scope);
        // Parameter expressions can give the function body its own var scope.
        let scope = self.semantic().scope_function_body(scope).unwrap_or(scope);
        let owner = self.semantic().scope(scope).node;
        let container = match self.ast.kind_data(owner) {
            NodeKindData::Function(function) => function.body(self.ast).node_id(),
            NodeKindData::ArrowFunctionExpression(arrow) => arrow
                .body(self.ast)
                .as_function_body(self.ast)
                .map_or(owner, |body| body.node_id()),
            _ => owner,
        };

        let id = BoundIdentifier::named(self, scope, base, SymbolFlags::FUNCTION_SCOPED_VAR);
        self.inject_variable(container, id.identifier);

        // BoundIdentifier retains the declaration identity; callers create fresh
        // registered references with id.reference_read(), rather than cloneNode(id).
        id
    }

    /// Queue a statement after the enclosing statement on the current path.
    /// Register its bindings and references in the destination scope first.
    /// Insertion requires a statement list. Wrap a lone branch body first.
    pub fn insert_after(&mut self, path: NodeId, statement: Stmt) {
        self.insert_adjacent(path, statement, Anchor::After);
    }

    pub(crate) fn insert_before(&mut self, path: NodeId, statement: Stmt) {
        self.insert_adjacent(path, statement, Anchor::Before);
    }

    fn insert_adjacent(&mut self, path: NodeId, statement: Stmt, position: fn(Stmt) -> Anchor) {
        let index = self
            .state
            .path
            .iter()
            .rposition(|&node| node == path)
            .expect("insertion target must be on the current traversal path");
        let mut anchor = path;
        let mut parents = self.state.path[..index].iter().rev().copied();
        let (container, anchor) = loop {
            let parent = parents
                .next()
                .expect("insertion needs a statement container");
            let statements = match self.ast.kind_data(parent) {
                NodeKindData::Program(node) => node.body(self.ast),
                NodeKindData::BlockStatement(node) => node.body(self.ast),
                NodeKindData::FunctionBody(node) => node.body(self.ast),
                NodeKindData::StaticBlock(node) => node.body(self.ast),
                NodeKindData::SwitchCase(node) => node.consequent(self.ast),
                NodeKindData::TsModuleBlock(node) => node.body(self.ast),
                NodeKindData::ExpressionStatement(_)
                | NodeKindData::LabeledStatement(_)
                | NodeKindData::ExportNamedDeclaration(_)
                | NodeKindData::ExportDefaultDeclaration(_) => {
                    // Only the outer statement occupies a slot in the list.
                    // Keep a label or export attached to its original child.
                    anchor = parent;
                    continue;
                }
                _ => unreachable!("insertion encountered an unsupported parent node kind"),
            };
            let anchor = statements
                .iter()
                .map(|slot| self.ast.get_node_in_sub_range(slot))
                .find(|node| node.node_id() == anchor)
                .expect("insertion anchor must belong to its statement container");
            break (parent, anchor);
        };
        self.inject_statement(container, statement, position(anchor));
    }
}
