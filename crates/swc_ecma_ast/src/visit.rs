use crate::{
    Accessibility, AssignmentOperator, Ast, AstNode, AstUtf8, AstWtf8, BinaryOperator, ClassType,
    FormalParameterKind, FunctionType, ImportOrExportKind, ImportPhase, LogicalOperator,
    MethodDefinitionKind, NodeId, PropertyKind, SourceType, Span, TsMappedTypeModifier,
    TsMethodSignatureKind, TsModuleDeclarationKind, TsTypeOperatorKind, UnaryOperator,
    UpdateOperator, VariableKind, Visit, VisitMut, VisitMutWith, VisitWith, brand::Brand,
};

/// Controls the current node's enter or exit phase.
///
/// `Skip` ends the remaining typed hooks for this visit; in enter it also skips
/// children and exit. `Stop` additionally stops the enclosing traversal.
/// Replacements end the old node's visit and are attached by the parent before
/// optionally visiting the new node from enter.
#[must_use]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum TraverseAction<T> {
    #[default]
    Continue,
    Skip,
    Stop,
    ReplaceContinue(T),
    ReplaceSkip(T),
    ReplaceStop(T),
}

impl<T> TraverseAction<T> {
    /// Lift a replacement into its containing field or variant type.
    #[inline]
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> TraverseAction<U> {
        match self {
            Self::Continue => TraverseAction::Continue,
            Self::Skip => TraverseAction::Skip,
            Self::Stop => TraverseAction::Stop,
            Self::ReplaceContinue(node) => TraverseAction::ReplaceContinue(f(node)),
            Self::ReplaceSkip(node) => TraverseAction::ReplaceSkip(f(node)),
            Self::ReplaceStop(node) => TraverseAction::ReplaceStop(f(node)),
        }
    }
}

/// Untyped result of a generated `walk_mut_*` function.
///
/// Every AST handle wraps a [`NodeId`], so walks share this representation and
/// enum dispatch passes inner results through without re-tagging them. The
/// public [`TraverseAction`] is restored only at the `traverse_mut_with`
/// boundary.
pub(crate) enum WalkMut<B> {
    /// All hooks ran, and no descendant stopped.
    Continue,
    /// A hook skipped the rest of the node.
    Skip,
    /// A hook stopped the traversal.
    Stop,
    ReplaceContinue(NodeId<B>),
    ReplaceSkip(NodeId<B>),
    ReplaceStop(NodeId<B>),
    /// All hooks ran, and a descendant stopped the traversal.
    Stopped,
}

impl<B> Clone for WalkMut<B> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}

impl<B> Copy for WalkMut<B> {}

impl<B> WalkMut<B> {
    /// Result of an enter hook that did not return `Continue`.
    #[inline]
    pub(crate) fn enter<T: AstNode<B>>(action: TraverseAction<T>) -> Self {
        match action {
            TraverseAction::Continue => Self::Continue,
            TraverseAction::Skip => Self::Skip,
            TraverseAction::Stop => Self::Stop,
            TraverseAction::ReplaceContinue(node) => Self::ReplaceContinue(node.node_id()),
            TraverseAction::ReplaceSkip(node) => Self::ReplaceSkip(node.node_id()),
            TraverseAction::ReplaceStop(node) => Self::ReplaceStop(node.node_id()),
        }
    }

    /// Result of an exit hook that did not return `Continue`. `children` is
    /// `Stopped` when a descendant stopped the traversal. The stop is
    /// preserved, but the exit hook can still replace its node.
    #[inline]
    pub(crate) fn exit<T: AstNode<B>>(action: TraverseAction<T>, children: Self) -> Self {
        let stopped = matches!(children, Self::Stopped);
        match action {
            TraverseAction::ReplaceContinue(node) | TraverseAction::ReplaceSkip(node)
                if stopped =>
            {
                Self::ReplaceStop(node.node_id())
            }
            TraverseAction::Continue | TraverseAction::Skip if stopped => Self::Stop,
            action => Self::enter(action),
        }
    }

    /// Convert to the owning slot's action. A skip is consumed at the node
    /// boundary.
    #[inline]
    pub(crate) fn into_action<T>(self, wrap: impl FnOnce(NodeId<B>) -> T) -> TraverseAction<T> {
        match self {
            Self::Continue | Self::Skip => TraverseAction::Continue,
            Self::Stop | Self::Stopped => TraverseAction::Stop,
            Self::ReplaceContinue(node) => TraverseAction::ReplaceContinue(wrap(node)),
            Self::ReplaceSkip(node) => TraverseAction::ReplaceSkip(wrap(node)),
            Self::ReplaceStop(node) => TraverseAction::ReplaceStop(wrap(node)),
        }
    }
}

/// Attach replacements before visiting them, and consume local skips without
/// propagating them to the owning node. Only a stop escapes the child slot.
#[inline]
pub(crate) fn traverse_mut_slot<'a, State, B, N, V>(
    mut node: N,
    traverser: &mut V,
    ctx: &mut TraverseMutCtx<'_, 'a, State, B>,
    mut attach: impl FnMut(&mut TraverseMutCtx<'_, 'a, State, B>, N),
) -> bool
where
    N: Copy + crate::TraverseMutWith<'a, State, B>,
    V: ?Sized + crate::TraverseMut<'a, State, B>,
{
    loop {
        match node.traverse_mut_with(traverser, ctx) {
            TraverseAction::Continue | TraverseAction::Skip => return false,
            TraverseAction::Stop => return true,
            TraverseAction::ReplaceContinue(replacement) => {
                attach(ctx, replacement);
                node = replacement;
            }
            TraverseAction::ReplaceSkip(replacement) => {
                attach(ctx, replacement);
                return false;
            }
            TraverseAction::ReplaceStop(replacement) => {
                attach(ctx, replacement);
                return true;
            }
        }
    }
}

/// Shared AST and mutable user state passed to every [`crate::Traverse`] hook.
///
/// AST mutation requires [`TraverseMutCtx`]:
pub struct TraverseCtx<'traverse, 'ast, State = (), B = Brand<'static>> {
    pub state: State,
    pub ast: &'traverse Ast<'ast, B>,
}

impl<'traverse, 'ast, State, B> TraverseCtx<'traverse, 'ast, State, B> {
    #[inline]
    pub fn new(ast: &'traverse Ast<'ast, B>, state: State) -> Self {
        Self { state, ast }
    }
}

/// Mutable AST state passed to every [`crate::TraverseMut`] hook.
pub struct TraverseMutCtx<'traverse, 'ast, State = (), B = Brand<'static>> {
    pub state: State,
    pub ast: &'traverse mut Ast<'ast, B>,
}

impl<'traverse, 'ast, State, B> TraverseMutCtx<'traverse, 'ast, State, B> {
    #[inline]
    pub fn new(ast: &'traverse mut Ast<'ast, B>, state: State) -> Self {
        Self { state, ast }
    }
}

macro_rules! dummy_visit_mut_impl {
    ($ty:ty) => {
        impl<'a, B, V: ?Sized + Visit<'a, B>> VisitWith<'a, V, B> for $ty {
            #[inline]
            fn visit_with(self, _visitor: &mut V) {}

            #[inline]
            fn visit_children_with(self, _visitor: &mut V) {}
        }

        impl<'a, B, V: ?Sized + VisitMut<'a, B>> VisitMutWith<'a, V, B> for $ty {
            #[inline]
            fn visit_mut_with(self, _visitor: &mut V) -> Option<Self> {
                None
            }

            #[inline]
            fn visit_mut_children_with(self, _visitor: &mut V) -> Option<Self> {
                None
            }
        }
    };
}

dummy_visit_mut_impl!(bool);
dummy_visit_mut_impl!(f64);
dummy_visit_mut_impl!(Span);
dummy_visit_mut_impl!(AstUtf8<B>);
dummy_visit_mut_impl!(AstWtf8<B>);
dummy_visit_mut_impl!(ImportPhase);
dummy_visit_mut_impl!(SourceType);
dummy_visit_mut_impl!(MethodDefinitionKind);
dummy_visit_mut_impl!(Accessibility);
dummy_visit_mut_impl!(ClassType);
dummy_visit_mut_impl!(BinaryOperator);
dummy_visit_mut_impl!(LogicalOperator);
dummy_visit_mut_impl!(UnaryOperator);
dummy_visit_mut_impl!(UpdateOperator);
dummy_visit_mut_impl!(AssignmentOperator);
dummy_visit_mut_impl!(VariableKind);
dummy_visit_mut_impl!(FunctionType);
dummy_visit_mut_impl!(FormalParameterKind);
dummy_visit_mut_impl!(PropertyKind);
dummy_visit_mut_impl!(ImportOrExportKind);
dummy_visit_mut_impl!(TsTypeOperatorKind);
dummy_visit_mut_impl!(TsMethodSignatureKind);
dummy_visit_mut_impl!(TsModuleDeclarationKind);
dummy_visit_mut_impl!(TsMappedTypeModifier);

#[cfg(not(all(target_arch = "wasm32", feature = "wasm_plugin")))]
mod walk {
    //! Table-driven read-only AST traversal for native flat SoA storage.
    //!
    //! [`Visit`](crate::Visit) monomorphizes a full traversal for every visitor
    //! (~10 KB of machine code each). The `Ast::walk*` methods share one
    //! compiled traversal backed by the layout tables (`NODE_CLONE_LAYOUTS`,
    //! `EXTRA_CLONE_OPS`, and `NODE_WALK_W0_POS`), visiting nodes in schema
    //! pre-order and calling back only for kinds enabled in [`WalkFilter`].
    //!
    //! # Choosing an entry point
    //!
    //! - **Simple queries (no `Skip` / `leave`)**:
    //!   - [`Ast::has_node`] — check whether any node matches the filter.
    //!   - [`Ast::any_node`] — check whether a predicate holds for any matching
    //!     node.
    //!   - [`Ast::for_each_node`] — run a closure on every matching node.
    //! - **Custom control flow (`Continue` / `Skip` / `Stop`)**:
    //!   - [`Ast::walk`] — pass a closure `FnMut(NodeKindData<B>) ->
    //!     WalkAction` (enter-only, starts at `root`).
    //!   - [`Ast::walk_with`] — pass a `&mut impl WalkVisitor<B>` when you need
    //!     paired [`WalkVisitor::enter`] / [`WalkVisitor::leave`] callbacks or
    //!     a reusable stateful visitor (starts at `root`).
    //!   - [`Ast::walk_descendants_with`] — like [`Ast::walk_with`], but skips
    //!     `root` itself and walks only its descendants (useful when a visitor
    //!     handles `root` specially and wants to resume walking its children
    //!     without re-entering `root`).

    use crate::{
        Ast, NodeId, NodeKind, NodeKindData,
        brand::Brand,
        native::{
            clone::{ExtraFieldOp, PayloadKind},
            generated::ast_clone_layout::{
                EXTRA_CLONE_OPS, NODE_CLONE_LAYOUTS, NODE_WALK_W0_POS, TS_TYPE_ROOT_KINDS,
            },
        },
    };

    /// The set of the kinds that the `NodeKind` predicate `$is` accepts.
    macro_rules! kinds_matching {
        ($is:ident) => {{
            let mut set = NodeKindSet::EMPTY;
            let mut index = 0;
            while index < NodeKind::COUNT {
                // SAFETY: `NodeKind` is `repr(u8)` with contiguous discriminants below `COUNT`.
                let kind = unsafe { std::mem::transmute::<u8, NodeKind>(index) };
                if kind.$is() {
                    set = set.with(kind);
                }
                index += 1;
            }
            set
        }};
    }

    /// A constant-time bitset of [`NodeKind`]s.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct NodeKindSet {
        words: [u64; Self::WORDS],
    }

    impl Default for NodeKindSet {
        #[inline]
        fn default() -> Self {
            Self::EMPTY
        }
    }

    impl NodeKindSet {
        const WORDS: usize = (NodeKind::COUNT as usize).div_ceil(64);

        /// The empty set.
        pub const EMPTY: Self = Self {
            words: [0; Self::WORDS],
        };

        /// The set containing every [`NodeKind`].
        pub const ALL: Self = {
            let mut set = Self::EMPTY;
            let mut index = 0;
            while index < NodeKind::COUNT {
                set.words[index as usize / 64] |= 1 << (index as usize % 64);
                index += 1;
            }
            set
        };

        /// The roots of pure TypeScript type subtrees, matching
        /// [`Visit::VISIT_TS_TYPES`](crate::Visit::VISIT_TS_TYPES).
        pub const TS_TYPES: Self = Self::of(TS_TYPE_ROOT_KINDS);

        /// The kinds of [`Stmt`](crate::Stmt).
        pub const STMTS: Self = kinds_matching!(is_stmt);

        /// The kinds of [`Expr`](crate::Expr).
        pub const EXPRS: Self = kinds_matching!(is_expr);

        /// Creates a set containing `kinds`.
        pub const fn of(kinds: &[NodeKind]) -> Self {
            let mut set = Self::EMPTY;
            let mut index = 0;
            while index < kinds.len() {
                set = set.with(kinds[index]);
                index += 1;
            }
            set
        }

        /// Returns this set with `kind` added.
        pub const fn with(mut self, kind: NodeKind) -> Self {
            self.words[kind as usize / 64] |= 1 << (kind as usize % 64);
            self
        }

        /// Returns this set with `kind` removed.
        pub const fn without(mut self, kind: NodeKind) -> Self {
            self.words[kind as usize / 64] &= !(1 << (kind as usize % 64));
            self
        }

        /// Returns the kinds in this set or in `other`.
        pub const fn union(mut self, other: Self) -> Self {
            let mut index = 0;
            while index < Self::WORDS {
                self.words[index] |= other.words[index];
                index += 1;
            }
            self
        }

        /// Returns the kinds in both this set and `other`.
        pub const fn intersection(mut self, other: Self) -> Self {
            let mut index = 0;
            while index < Self::WORDS {
                self.words[index] &= other.words[index];
                index += 1;
            }
            self
        }

        /// Returns the kinds in this set that are not in `other`.
        pub const fn difference(mut self, other: Self) -> Self {
            let mut index = 0;
            while index < Self::WORDS {
                self.words[index] &= !other.words[index];
                index += 1;
            }
            self
        }

        /// Whether the set contains no kinds.
        #[inline]
        pub const fn is_empty(&self) -> bool {
            let mut index = 0;
            while index < Self::WORDS {
                if self.words[index] != 0 {
                    return false;
                }
                index += 1;
            }
            true
        }

        /// Whether the set contains `kind`.
        #[inline]
        pub const fn contains(&self, kind: NodeKind) -> bool {
            self.words[kind as usize / 64] >> (kind as usize % 64) & 1 != 0
        }
    }

    /// How [`Ast::walk`] continues after entering a node.
    #[must_use]
    #[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
    pub enum WalkAction {
        /// Walk the children of the node.
        #[default]
        Continue,
        /// Do not walk the children of the node.
        Skip,
        /// Stop the walk immediately.
        Stop,
    }

    /// Whether a walk finished all reachable nodes or stopped early.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum WalkOutcome {
        /// Every unskipped node was visited.
        Completed,
        /// A visitor returned [`WalkAction::Stop`].
        Stopped,
    }

    impl WalkOutcome {
        /// Whether a visitor returned [`WalkAction::Stop`].
        #[inline]
        pub const fn is_stopped(self) -> bool {
            matches!(self, Self::Stopped)
        }

        /// Whether the walk finished without stopping early.
        #[inline]
        pub const fn is_completed(self) -> bool {
            matches!(self, Self::Completed)
        }
    }

    /// Configures which [`NodeKind`]s a walk enters, leaves, or skips.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct WalkFilter {
        enter: NodeKindSet,
        leave: NodeKindSet,
        skip: NodeKindSet,
    }

    impl WalkFilter {
        /// Enters the nodes in `enter`, without skipping any subtree.
        pub const fn new(enter: NodeKindSet) -> Self {
            Self {
                enter,
                leave: NodeKindSet::EMPTY,
                skip: NodeKindSet::EMPTY,
            }
        }

        /// Enters the nodes of `kinds`, without skipping any subtree.
        pub const fn enter(kinds: &[NodeKind]) -> Self {
            Self::new(NodeKindSet::of(kinds))
        }

        /// Enters the nodes of `kinds` and skips pure TypeScript type subtrees.
        ///
        /// Shorthand for `WalkFilter::enter(kinds).skip_ts_types()`.
        pub const fn js(kinds: &[NodeKind]) -> Self {
            Self::enter(kinds).skip_ts_types()
        }

        /// Returns this filter with pure TypeScript type subtrees also skipped.
        pub const fn skip_ts_types(self) -> Self {
            self.skip_set(NodeKindSet::TS_TYPES)
        }

        /// Returns this filter with `kinds` and their descendants also skipped.
        pub const fn skip(self, kinds: &[NodeKind]) -> Self {
            self.skip_set(NodeKindSet::of(kinds))
        }

        /// Returns this filter with `kinds` and their descendants also skipped.
        pub const fn skip_set(mut self, kinds: NodeKindSet) -> Self {
            self.skip = self.skip.union(kinds);
            self
        }

        /// Returns this filter with [`WalkVisitor::leave`] also called for
        /// `kinds`.
        pub const fn leave(self, kinds: &[NodeKind]) -> Self {
            self.leave_set(NodeKindSet::of(kinds))
        }

        /// Returns this filter with [`WalkVisitor::leave`] also called for
        /// `kinds`.
        pub const fn leave_set(mut self, kinds: NodeKindSet) -> Self {
            self.leave = self.leave.union(kinds);
            self
        }

        /// The kinds that trigger enter callbacks.
        #[inline]
        pub const fn enter_kinds(&self) -> NodeKindSet {
            self.enter
        }

        /// The kinds that trigger leave callbacks.
        #[inline]
        pub const fn leave_kinds(&self) -> NodeKindSet {
            self.leave
        }

        /// The kinds that are skipped with their descendants.
        #[inline]
        pub const fn skip_kinds(&self) -> NodeKindSet {
            self.skip
        }
    }

    /// A visitor for [`Ast::walk_with`] and [`Ast::walk_descendants_with`].
    pub trait WalkVisitor<B = Brand<'static>> {
        /// Called before the children of `node`, for kinds in
        /// [`WalkFilter::enter_kinds`].
        fn enter(&mut self, node: NodeKindData<B>) -> WalkAction;

        /// Called after the children of `node`, for kinds in
        /// [`WalkFilter::leave_kinds`].
        ///
        /// Not called when [`Self::enter`] returned [`WalkAction::Skip`] or
        /// [`WalkAction::Stop`]. Still called when a descendant returned
        /// [`WalkAction::Stop`] so stack state stays balanced.
        #[inline]
        fn leave(&mut self, _node: NodeKindData<B>) {}
    }

    struct ClosureVisitor<F>(F);

    impl<B, F: FnMut(NodeKindData<B>) -> WalkAction> WalkVisitor<B> for ClosureVisitor<F> {
        #[inline]
        fn enter(&mut self, node: NodeKindData<B>) -> WalkAction {
            (self.0)(node)
        }
    }

    struct StopOnEnter;

    impl<B> WalkVisitor<B> for StopOnEnter {
        #[inline]
        fn enter(&mut self, _node: NodeKindData<B>) -> WalkAction {
            WalkAction::Stop
        }
    }

    impl<B> Ast<'_, B> {
        /// Walks `root` and its descendants in schema pre-order using a
        /// closure.
        ///
        /// Calls `on_enter` for each unskipped node in `filter.enter_kinds()`,
        /// letting the closure control traversal with [`WalkAction::Continue`],
        /// [`WalkAction::Skip`], or [`WalkAction::Stop`].
        ///
        /// - Use [`Self::has_node`], [`Self::any_node`], or
        ///   [`Self::for_each_node`] when you do not need [`WalkAction::Skip`].
        /// - Use [`Self::walk_with`] when you need [`WalkVisitor::leave`] or a
        ///   stateful [`WalkVisitor`] struct.
        #[inline]
        pub fn walk(
            &self,
            root: impl Into<NodeId<B>>,
            filter: &WalkFilter,
            on_enter: impl FnMut(NodeKindData<B>) -> WalkAction,
        ) -> WalkOutcome {
            let mut visitor = ClosureVisitor(on_enter);
            self.walk_raw(root.into(), filter, &mut visitor)
        }

        /// Walks `root` and its descendants in schema pre-order using a
        /// [`WalkVisitor`].
        ///
        /// Unlike [`Self::walk`], this takes a `&mut impl WalkVisitor<B>` so a
        /// stateful visitor can receive both [`WalkVisitor::enter`] and
        /// [`WalkVisitor::leave`] callbacks (for kinds in
        /// `filter.leave_kinds()`).
        #[inline]
        pub fn walk_with(
            &self,
            root: impl Into<NodeId<B>>,
            filter: &WalkFilter,
            visitor: &mut impl WalkVisitor<B>,
        ) -> WalkOutcome {
            self.walk_raw(root.into(), filter, visitor)
        }

        /// Walks only the descendants of `root` using a [`WalkVisitor`],
        /// without entering, leaving, or skip-checking `root` itself.
        ///
        /// Use this instead of [`Self::walk_with`] when `root` has already been
        /// handled (for example, inside [`WalkVisitor::enter`] or when the root
        /// node's own kind should not trigger its own filter rule).
        #[inline]
        pub fn walk_descendants_with(
            &self,
            root: impl Into<NodeId<B>>,
            filter: &WalkFilter,
            visitor: &mut impl WalkVisitor<B>,
        ) -> WalkOutcome {
            self.walk_descendants_raw(root.into(), filter, visitor)
        }

        /// Returns whether `root` or any unskipped descendant matches
        /// `filter.enter_kinds()`, stopping at the first match.
        #[inline]
        pub fn has_node(&self, root: impl Into<NodeId<B>>, filter: &WalkFilter) -> bool {
            let mut visitor = StopOnEnter;
            self.walk_raw(root.into(), filter, &mut visitor)
                .is_stopped()
        }

        /// Returns whether `predicate` returns `true` for `root` or any
        /// unskipped descendant in `filter.enter_kinds()`, stopping at the
        /// first `true`.
        #[inline]
        pub fn any_node(
            &self,
            root: impl Into<NodeId<B>>,
            filter: &WalkFilter,
            mut predicate: impl FnMut(NodeKindData<B>) -> bool,
        ) -> bool {
            let mut visitor = ClosureVisitor(move |node| {
                if predicate(node) {
                    WalkAction::Stop
                } else {
                    WalkAction::Continue
                }
            });
            self.walk_raw(root.into(), filter, &mut visitor)
                .is_stopped()
        }

        /// Calls `on_enter` on `root` and every unskipped descendant in
        /// `filter.enter_kinds()` in schema pre-order, without early exit or
        /// per-node skipping.
        #[inline]
        pub fn for_each_node(
            &self,
            root: impl Into<NodeId<B>>,
            filter: &WalkFilter,
            mut on_enter: impl FnMut(NodeKindData<B>),
        ) {
            let mut visitor = ClosureVisitor(move |node| {
                on_enter(node);
                WalkAction::Continue
            });
            self.walk_raw(root.into(), filter, &mut visitor);
        }

        fn walk_raw(
            &self,
            root: NodeId<B>,
            filter: &WalkFilter,
            visitor: &mut dyn WalkVisitor<B>,
        ) -> WalkOutcome {
            let stopped = Walker {
                ast: self,
                filter,
                visitor,
                has_leave: !filter.leave.is_empty(),
            }
            .node(root.into_raw().raw());
            if stopped {
                WalkOutcome::Stopped
            } else {
                WalkOutcome::Completed
            }
        }

        fn walk_descendants_raw(
            &self,
            root: NodeId<B>,
            filter: &WalkFilter,
            visitor: &mut dyn WalkVisitor<B>,
        ) -> WalkOutcome {
            let raw = root.into_raw();
            let stopped = Walker {
                ast: self,
                filter,
                visitor,
                has_leave: !filter.leave.is_empty(),
            }
            .children(raw.raw(), *self.nodes.kind(raw));
            if stopped {
                WalkOutcome::Stopped
            } else {
                WalkOutcome::Completed
            }
        }
    }

    struct Walker<'w, 'a, B> {
        ast: &'w Ast<'a, B>,
        filter: &'w WalkFilter,
        visitor: &'w mut dyn WalkVisitor<B>,
        has_leave: bool,
    }

    impl<B> Walker<'_, '_, B> {
        /// Returns whether the visitor stopped the walk.
        #[inline]
        fn node(&mut self, raw: u32) -> bool {
            // SAFETY: Handles and stored edges point to initialized nodes; see `Ast`.
            let kind = unsafe {
                *self
                    .ast
                    .nodes
                    .kind_unchecked(NodeId::from_raw_unchecked(raw))
            };
            if self.filter.skip.contains(kind) {
                return false;
            }
            if self.filter.enter.contains(kind) {
                // SAFETY: `kind` is the concrete `NodeKind` stored at `raw`.
                let data = unsafe { NodeKindData::from_raw_parts(kind, NodeId::new(raw)) };
                match self.visitor.enter(data) {
                    WalkAction::Continue => {}
                    WalkAction::Skip => return false,
                    WalkAction::Stop => return true,
                }
            }
            // Pure leaf nodes (including partial nodes with no child handles) are
            // about half of all nodes.
            let is_leaf = NODE_CLONE_LAYOUTS[kind as usize].kind as u8
                <= PayloadKind::PartialRawNoChildren as u8;
            if !self.has_leave || !self.filter.leave.contains(kind) {
                return !is_leaf && self.children(raw, kind);
            }
            let stopped = if is_leaf {
                false
            } else {
                self.children(raw, kind)
            };
            // SAFETY: `kind` is the concrete `NodeKind` stored at `raw`.
            let data = unsafe { NodeKindData::from_raw_parts(kind, NodeId::new(raw)) };
            self.visitor.leave(data);
            stopped
        }

        #[inline]
        fn opt_node(&mut self, raw: u32) -> bool {
            raw != u32::MAX && self.node(raw)
        }

        fn sub_range(&mut self, start: u32, end: u32) -> bool {
            // An absent optional range has `u32::MAX` for both ends.
            (start..end).any(|index| {
                let raw = self.extra(index);
                self.opt_node(raw)
            })
        }

        #[inline]
        fn extra(&self, index: u32) -> u32 {
            let extra_data = self.ast.extra_data.as_raw_slice();
            // SAFETY: Fields and ranges of a stored node are in bounds; see `Ast`.
            unsafe { extra_data.get_unchecked(index as usize).raw() }
        }

        #[inline]
        fn extra_ops(&mut self, mut index: u32, ops: &[ExtraFieldOp]) -> (bool, u32) {
            for op in ops {
                let stopped = match op {
                    ExtraFieldOp::Node | ExtraFieldOp::OptNode => {
                        let raw = self.extra(index);
                        index += 1;
                        self.opt_node(raw)
                    }
                    ExtraFieldOp::SubRange | ExtraFieldOp::OptSubRange => {
                        let (start, end) = (self.extra(index), self.extra(index + 1));
                        index += 2;
                        self.sub_range(start, end)
                    }
                    ExtraFieldOp::Raw1 => {
                        index += 1;
                        false
                    }
                    ExtraFieldOp::Raw2
                    | ExtraFieldOp::String
                    | ExtraFieldOp::OptString
                    | ExtraFieldOp::Span
                    | ExtraFieldOp::OptSpan => {
                        index += 2;
                        false
                    }
                };
                if stopped {
                    return (true, index);
                }
            }
            (false, index)
        }

        #[inline(never)]
        fn children(&mut self, raw: u32, kind: NodeKind) -> bool {
            let layout = NODE_CLONE_LAYOUTS[kind as usize];
            // SAFETY: `raw` is a stored node, and every payload is eight
            // initialized bytes that are valid as `u32`s.
            let [w0, w1] = unsafe {
                self.ast
                    .nodes
                    .data_unchecked(NodeId::from_raw_unchecked(raw))
                    .words
            };
            match layout.kind {
                PayloadKind::Raw
                | PayloadKind::String
                | PayloadKind::Span
                | PayloadKind::OptStringU64
                | PayloadKind::Partial2Strings
                | PayloadKind::PartialRaw2OptString
                | PayloadKind::PartialRawNoChildren => return false,
                PayloadKind::NodeRaw | PayloadKind::OptNodeRaw => return self.opt_node(w0),
                PayloadKind::RawNode | PayloadKind::RawOptNode => return self.opt_node(w1),
                PayloadKind::NodeNode
                | PayloadKind::NodeOptNode
                | PayloadKind::OptNodeNode
                | PayloadKind::OptNodeOptNode => return self.opt_node(w0) || self.opt_node(w1),
                PayloadKind::SubRange => return self.sub_range(w0, w1),
                PayloadKind::PartialRaw
                | PayloadKind::PartialNodeOptNodeSubRange
                | PayloadKind::PartialNode2OptNodes
                | PayloadKind::PartialOptNodeSubRange
                | PayloadKind::PartialNode
                | PayloadKind::PartialOptNode => {}
            }
            let start = layout.extra_ops_start as usize;
            let ops = &EXTRA_CLONE_OPS[start..start + layout.extra_ops_len as usize];
            let w0_pos = NODE_WALK_W0_POS[kind as usize] as usize;
            if w0_pos == 0 {
                return self.opt_node(w0) || self.extra_ops(w1, ops).0;
            }
            if w0_pos > ops.len() {
                return self.extra_ops(w1, ops).0;
            }
            let (stopped, next_index) = self.extra_ops(w1, &ops[..w0_pos]);
            stopped || self.opt_node(w0) || self.extra_ops(next_index, &ops[w0_pos..]).0
        }
    }
}

#[cfg(not(all(target_arch = "wasm32", feature = "wasm_plugin")))]
pub use walk::{NodeKindSet, WalkAction, WalkFilter, WalkOutcome, WalkVisitor};

#[cfg(all(test, not(all(target_arch = "wasm32", feature = "wasm_plugin"))))]
mod tests {
    use swc_next_allocator::Allocator;

    use crate::{
        Ast, BinaryExpression, BinaryOperator, DUMMY_SP, Expr, ExpressionStatement,
        IdentifierReference, NodeId, NodeKind, TraverseAction, TraverseMut, TraverseMutCtx,
        TraverseMutWith,
    };

    /// Stops at the first identifier and records the hooks that still run.
    struct StopAtIdentifier {
        replace_binary: bool,
        hooks: Vec<&'static str>,
    }

    impl<'a> TraverseMut<'a> for StopAtIdentifier {
        fn enter_identifier_reference(
            &mut self,
            _node: IdentifierReference,
            _ctx: &mut TraverseMutCtx<'_, 'a>,
        ) -> TraverseAction<IdentifierReference> {
            self.hooks.push("enter_identifier_reference");
            TraverseAction::Stop
        }

        fn exit_binary_expression(
            &mut self,
            _node: BinaryExpression,
            ctx: &mut TraverseMutCtx<'_, 'a>,
        ) -> TraverseAction<BinaryExpression> {
            self.hooks.push("exit_binary_expression");
            if self.replace_binary {
                let left = Expr::NullLiteral(ctx.ast.null_literal(DUMMY_SP));
                let right = Expr::NullLiteral(ctx.ast.null_literal(DUMMY_SP));
                let replacement =
                    ctx.ast
                        .binary_expression(DUMMY_SP, left, right, BinaryOperator::Add);
                TraverseAction::ReplaceContinue(replacement)
            } else {
                TraverseAction::Continue
            }
        }

        fn exit_expr(
            &mut self,
            _node: Expr,
            _ctx: &mut TraverseMutCtx<'_, 'a>,
        ) -> TraverseAction<Expr> {
            self.hooks.push("exit_expr");
            TraverseAction::Continue
        }

        fn exit_expression_statement(
            &mut self,
            _node: ExpressionStatement,
            _ctx: &mut TraverseMutCtx<'_, 'a>,
        ) -> TraverseAction<ExpressionStatement> {
            self.hooks.push("exit_expression_statement");
            TraverseAction::Continue
        }
    }

    fn statement(ast: &mut Ast<'_>) -> ExpressionStatement {
        let a = ast.add_utf8("a");
        let a = Expr::IdentifierReference(ast.identifier_reference(DUMMY_SP, a));
        let b = ast.add_utf8("b");
        let b = Expr::IdentifierReference(ast.identifier_reference(DUMMY_SP, b));
        let binary = ast.binary_expression(DUMMY_SP, a, b, BinaryOperator::Add);
        ast.expression_statement(DUMMY_SP, Expr::BinaryExpression(binary))
    }

    #[test]
    fn traverse_mut_filter() {
        struct Replace {
            replacement: Expr,
            visited: Vec<NodeId>,
        }

        impl<'a> TraverseMut<'a> for Replace {
            fn skip_node(&self, node: NodeId, _: &TraverseMutCtx<'_, 'a>) -> bool {
                node == self.replacement.node_id()
            }

            fn enter_node(&mut self, node: NodeId, _: &mut TraverseMutCtx<'_, 'a>) {
                self.visited.push(node);
            }

            fn enter_expr(
                &mut self,
                expr: Expr,
                ctx: &mut TraverseMutCtx<'_, 'a>,
            ) -> TraverseAction<Expr> {
                if expr.is_binary_expression(ctx.ast) {
                    TraverseAction::ReplaceContinue(self.replacement)
                } else {
                    TraverseAction::Stop
                }
            }

            fn exit_node(&mut self, node: NodeId, _: &mut TraverseMutCtx<'_, 'a>) {
                self.visited.push(node);
            }
        }

        let allocator = Allocator::new();
        // SAFETY: All handles used below belong to this AST and remain valid.
        let mut ast = unsafe { Ast::new("", &allocator) };
        let stmt = statement(&mut ast);
        let binary = stmt.expression(&ast);
        let replacement = binary.as_binary_expression(&ast).unwrap().left(&ast);
        let mut visitor = Replace {
            replacement,
            visited: Vec::new(),
        };
        let mut ctx = TraverseMutCtx::new(&mut ast, ());
        let action = stmt.traverse_mut_with(&mut visitor, &mut ctx);
        assert_eq!(action, TraverseAction::Continue);
        assert_eq!(stmt.expression(&ast), replacement);
        let stmt = stmt.node_id();
        let binary = binary.node_id();
        assert_eq!(visitor.visited, [stmt, binary, binary, stmt]);
    }

    fn traverse(
        ast: &mut Ast<'_>,
        stmt: ExpressionStatement,
        replace_binary: bool,
    ) -> (TraverseAction<ExpressionStatement>, Vec<&'static str>) {
        let mut traverser = StopAtIdentifier {
            replace_binary,
            hooks: Vec::new(),
        };
        let mut ctx = TraverseMutCtx::new(ast, ());
        let action = stmt.traverse_mut_with(&mut traverser, &mut ctx);
        (action, traverser.hooks)
    }

    #[test]
    fn traverse_mut_descendant_stop() {
        let allocator = Allocator::new();
        // SAFETY: All handles used below belong to this AST and remain valid.
        let mut ast = unsafe { Ast::new("", &allocator) };

        let stmt = statement(&mut ast);
        let (action, hooks) = traverse(&mut ast, stmt, false);
        assert_eq!(action, TraverseAction::Stop);
        assert_eq!(
            hooks,
            [
                "enter_identifier_reference",
                "exit_binary_expression",
                "exit_expr",
                "exit_expression_statement"
            ]
        );

        let stmt = statement(&mut ast);
        let original = stmt.expression(&ast).node_id();
        let (action, hooks) = traverse(&mut ast, stmt, true);
        assert_eq!(action, TraverseAction::Stop);
        assert_eq!(
            hooks,
            [
                "enter_identifier_reference",
                "exit_binary_expression",
                "exit_expression_statement"
            ]
        );
        let replacement = stmt.expression(&ast).node_id();
        assert_ne!(replacement, original);
        assert_eq!(ast.node_kind(replacement), NodeKind::BinaryExpression);
    }
}
