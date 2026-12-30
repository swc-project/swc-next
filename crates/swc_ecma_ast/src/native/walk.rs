//! Table-driven read-only AST traversal for native flat SoA storage.
//!
//! [`Visit`](crate::Visit) generates a typed traversal of the whole AST for each
//! visitor, which costs about 10 KB of machine code. [`Ast::walk`] is compiled
//! once: it finds children through the descriptor table that cloning uses
//! (`NODE_CLONE_LAYOUTS`), and calls the visitor only for the kinds it asks for.

use super::{
    Ast,
    clone::{ExtraFieldOp, PayloadKind},
    generated::ast_clone_layout::{EXTRA_CLONE_OPS, NODE_CLONE_LAYOUTS},
};
use crate::{NodeId, NodeKind, brand::Brand};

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

/// A constant-time set of [`NodeKind`]s.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeKindSet {
    words: [u64; Self::WORDS],
}

impl NodeKindSet {
    const WORDS: usize = (NodeKind::COUNT as usize).div_ceil(64);

    /// The set without kinds.
    pub const EMPTY: Self = Self {
        words: [0; Self::WORDS],
    };

    /// The roots of pure TypeScript type subtrees, which
    /// [`Visit::VISIT_TS_TYPES`](crate::Visit::VISIT_TS_TYPES) controls.
    pub const TS_TYPES: Self = kinds_matching!(is_ts_type).union(Self::of(&[
        NodeKind::TsTypeAnnotation,
        NodeKind::TsTypeParameterDeclaration,
        NodeKind::TsTypeParameterInstantiation,
        NodeKind::TsInterfaceDeclaration,
        NodeKind::TsTypeAliasDeclaration,
        NodeKind::TsClassImplements,
        NodeKind::TsIndexSignature,
        NodeKind::TsThisParameter,
        NodeKind::TsNamespaceExportDeclaration,
        NodeKind::TsGlobalDeclaration,
    ]));

    /// The kinds of [`Stmt`](crate::Stmt).
    pub const STMTS: Self = kinds_matching!(is_stmt);

    /// The kinds of [`Expr`](crate::Expr).
    pub const EXPRS: Self = kinds_matching!(is_expr);

    /// Creates a set of `kinds`.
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

    /// Returns the kinds that are in this set or in `other`.
    pub const fn union(mut self, other: Self) -> Self {
        let mut index = 0;
        while index < Self::WORDS {
            self.words[index] |= other.words[index];
            index += 1;
        }
        self
    }

    /// Whether the set has `kind`.
    #[inline]
    pub const fn contains(&self, kind: NodeKind) -> bool {
        self.words[kind as usize / 64] >> (kind as usize % 64) & 1 != 0
    }
}

/// How [`Ast::walk`] continues after [`NodeVisitor::enter`].
#[must_use]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WalkAction {
    /// Walk the children of the node.
    Continue,
    /// Do not walk the children of the node.
    Skip,
    /// End the walk.
    Stop,
}

/// The nodes that a [`NodeVisitor`] enters or skips.
#[derive(Debug, Clone, Copy)]
pub struct WalkFilter {
    /// The kinds that are passed to [`NodeVisitor::enter`]. The walk goes
    /// through nodes of other kinds without a call.
    pub enter: NodeKindSet,
    /// The kinds that are ignored with their descendants, also when they are
    /// in `enter`.
    pub skip: NodeKindSet,
}

impl WalkFilter {
    /// Enters the nodes of `kinds`, and skips pure TypeScript type subtrees.
    pub const fn values(kinds: &[NodeKind]) -> Self {
        Self {
            enter: NodeKindSet::of(kinds),
            skip: NodeKindSet::TS_TYPES,
        }
    }

    /// Returns this filter that also skips `kinds`.
    pub const fn skipping(mut self, kinds: &[NodeKind]) -> Self {
        self.skip = self.skip.union(NodeKindSet::of(kinds));
        self
    }
}

/// A visitor for [`Ast::walk`], also implemented by closures.
pub trait NodeVisitor<B = Brand<'static>> {
    /// Called before the children of `node`, for the kinds in
    /// [`WalkFilter::enter`].
    fn enter(&mut self, node: NodeId<B>) -> WalkAction;
}

impl<B, F: FnMut(NodeId<B>) -> WalkAction> NodeVisitor<B> for F {
    #[inline]
    fn enter(&mut self, node: NodeId<B>) -> WalkAction {
        self(node)
    }
}

impl<B> Ast<'_, B> {
    /// Walks `node` and its descendants, parents first, and returns whether the
    /// visitor stopped the walk. Children are walked in storage order, which
    /// differs from source order for a rest element: it comes before the other
    /// elements of its pattern or parameter list.
    ///
    /// Prefer this to `Visit` for visitors that act on few node kinds and are
    /// not on a hot path: it adds no traversal code for each visitor.
    pub fn walk(
        &self,
        node: NodeId<B>,
        filter: &WalkFilter,
        visitor: &mut dyn NodeVisitor<B>,
    ) -> bool {
        Walker {
            ast: self,
            filter,
            visitor,
        }
        .node(node.into_raw().raw())
    }

    /// Walks the descendants of `node` as [`Self::walk`] does, without `node`.
    pub fn walk_children(
        &self,
        node: NodeId<B>,
        filter: &WalkFilter,
        visitor: &mut dyn NodeVisitor<B>,
    ) -> bool {
        let raw = node.into_raw();
        Walker {
            ast: self,
            filter,
            visitor,
        }
        .children(raw.raw(), *self.nodes.kind(raw))
    }
}

struct Walker<'w, 'a, B> {
    ast: &'w Ast<'a, B>,
    filter: &'w WalkFilter,
    visitor: &'w mut dyn NodeVisitor<B>,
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
            match self.visitor.enter(NodeId::new(raw)) {
                WalkAction::Continue => {}
                WalkAction::Skip => return false,
                WalkAction::Stop => return true,
            }
        }
        // Leaves are about half of the nodes.
        if NODE_CLONE_LAYOUTS[kind as usize].kind as u8 <= PayloadKind::OptStringU64 as u8 {
            return false;
        }
        self.children(raw, kind)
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
            PayloadKind::PartialRaw => {}
            PayloadKind::PartialNodeOptNodeSubRange
            | PayloadKind::PartialNode2OptNodes
            | PayloadKind::PartialOptNodeSubRange
            | PayloadKind::PartialNode
            | PayloadKind::PartialOptNode => {
                if self.opt_node(w0) {
                    return true;
                }
            }
        }
        let start = layout.extra_ops_start as usize;
        let mut index = w1;
        for op in &EXTRA_CLONE_OPS[start..start + layout.extra_ops_len as usize] {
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
                return true;
            }
        }
        false
    }
}
